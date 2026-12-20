//! Optional Fluid GGUF backend. The GPU driver and native ABI live in a
//! separate copy of this binary. A failed or stalled worker cannot take down GTK.
use crate::i18n::tr;
use anyhow::{ensure, Context, Result};
use std::{
    env,
    ffi::{c_char, c_void, CStr, CString},
    io::{BufRead, BufReader, Read, Write},
    os::{
        fd::{AsFd, OwnedFd},
        unix::net::UnixStream,
    },
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::Duration,
};

const LIMIT: usize = 16_000 * 16;
const ASR: &str = "fluid-speech-pro-q8_0.gguf";
const VAD: &str = "silero-vad-f16.gguf";
const ASR_BYTES: u64 = 940663968;
const VAD_BYTES: u64 = 1264928;

pub fn revision() -> Option<crate::models::Revision> {
    let root = installation().ok()?;
    if !root
        .join("vendor/parakeet.cpp/build/libparakeet.so")
        .is_file()
    {
        return None;
    }
    crate::models::Revision::new(&root.join("models"), [(ASR, ASR_BYTES), (VAD, VAD_BYTES)])
}

pub struct Worker {
    child: Child,
    wire: UnixStream,
}
impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
fn installation() -> Result<PathBuf> {
    if let Some(dir) = env::var_os("FLUID_DIR") {
        return Ok(PathBuf::from(dir).canonicalize()?);
    }
    Ok(crate::config::data()
        .parent()
        .context(tr("Missing data directory", "Falta la carpeta de datos"))?
        .join("fluid-captions")
        .canonicalize()?)
}

impl Worker {
    pub fn alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
    pub fn start() -> Result<Self> {
        let root = installation()?;
        let lib = root.join("vendor/parakeet.cpp/build");
        ensure!(
            lib.join("libparakeet.so").is_file(),
            tr("Missing libparakeet.so", "Falta libparakeet.so")
        );
        let (wire, child_socket) = UnixStream::pair()?;
        wire.set_read_timeout(Some(Duration::from_secs(20)))?;
        wire.set_write_timeout(Some(Duration::from_secs(5)))?;
        let mut child = Command::new(env::current_exe()?)
            .arg("--fluid-vulkan-worker")
            .env("FLUID_DIR", root)
            .env("PARAKEET_DEVICE", "Vulkan0")
            .env("LANGUAGE", tr("en", "es"))
            .env("LD_LIBRARY_PATH", lib)
            .stdin(Stdio::from(OwnedFd::from(child_socket)))
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()?;
        let stderr = child.stderr.take().unwrap();
        let verbose = env::var_os("FLUID_VERBOSE").is_some();
        std::thread::spawn(move || {
            for line in BufReader::new(stderr).split(b'\n').map_while(Result::ok) {
                let text = String::from_utf8_lossy(&line);
                let info = text.starts_with("[parakeet] pk::Backend using device: ")
                    || text.strip_prefix("ggml_vulkan: ").is_some_and(|msg| {
                        msg.starts_with("Found ")
                            || (msg.contains(" | uma:") && msg.starts_with(char::is_numeric))
                    });
                if verbose || !info {
                    eprintln!("{text}");
                }
            }
        });
        let mut worker = Self { child, wire };
        let mut ready = [0; 4];
        worker
            .wire
            .read_exact(&mut ready)
            .context(tr("Vulkan unavailable", "Vulkan no disponible"))?;
        ensure!(
            &ready == b"VK11",
            tr("Vulkan unavailable", "Vulkan no disponible")
        );
        worker.wire.set_read_timeout(Some(Duration::from_secs(8)))?;
        Ok(worker)
    }
    pub fn transcribe(&mut self, pcm: &[f32]) -> Result<String> {
        ensure!(
            (1..=LIMIT).contains(&pcm.len()),
            tr("Invalid audio length", "Duración de audio no válida")
        );
        let mut frame = Vec::with_capacity(4 + pcm.len() * 4);
        frame.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
        for sample in pcm {
            frame.extend_from_slice(&sample.to_le_bytes());
        }
        self.wire.write_all(&frame)?;
        let mut len = [0; 4];
        self.wire.read_exact(&mut len)?;
        let n = u32::from_le_bytes(len) as usize;
        ensure!(
            n <= 65536,
            tr("Invalid GPU response", "Respuesta no válida de la GPU")
        );
        let mut text = vec![0; n];
        self.wire.read_exact(&mut text)?;
        Ok(String::from_utf8(text)?)
    }
}

type Handle = *mut c_void;
type Load = unsafe extern "C" fn(*const c_char) -> Handle;
type Free = unsafe extern "C" fn(Handle);
type Release = unsafe extern "C" fn(*mut c_char);
type Transcribe = unsafe extern "C" fn(Handle, *const f32, i32, i32, i32) -> *mut c_char;
type Detect = unsafe extern "C" fn(Handle, *const f32, i32, i32, *const c_char) -> *mut c_char;

pub fn serve() -> Result<()> {
    let mut wire = UnixStream::from(std::io::stdin().as_fd().try_clone_to_owned()?);
    wire.peer_addr().context(tr(
        "Private worker socket required",
        "Se necesita un socket privado para el proceso de voz",
    ))?;
    let root = installation()?;
    let models = root.join("models");
    let verify = |name: &str, size: u64, hash: &str| -> Result<()> {
        ensure!(
            crate::models::verified(&models.join(name), size, hash)?,
            "{name} · {}",
            tr("File missing or invalid", "Archivo ausente o no válido")
        );
        Ok(())
    };
    // SAFETY: The trusted native installation exposes the parakeet.cpp ABI 11
    // signatures in include/parakeet_capi.h. Keep the library alive until all
    // calls complete. Input slices remain valid throughout each synchronous call.
    let lib =
        unsafe { libloading::Library::new(root.join("vendor/parakeet.cpp/build/libparakeet.so"))? };
    let (load, free, release, detect, transcribe) = unsafe {
        let version = lib.get::<unsafe extern "C" fn() -> i32>("parakeet_capi_abi_version")?;
        ensure!(
            version() == 11,
            tr(
                "libparakeet ABI 11 required",
                "Se necesita libparakeet ABI 11"
            )
        );
        (
            *lib.get::<Load>("parakeet_capi_load")?,
            *lib.get::<Free>("parakeet_capi_free")?,
            *lib.get::<Release>("parakeet_capi_free_string")?,
            *lib.get::<Detect>("parakeet_capi_vad_pcm_json")?,
            *lib.get::<Transcribe>("parakeet_capi_transcribe_pcm")?,
        )
    };
    let open = |name: &str| -> Result<Handle> {
        let path = CString::new(models.join(name).as_os_str().as_encoded_bytes())?;
        let ctx = unsafe { load(path.as_ptr()) };
        ensure!(
            !ctx.is_null(),
            "{} {name}",
            tr("Could not open", "No se pudo abrir")
        );
        Ok(ctx)
    };
    let take = |p: *mut c_char| -> Result<Vec<u8>> {
        ensure!(
            !p.is_null(),
            tr("GPU inference failed", "Falló la inferencia en la GPU")
        );
        // The ABI transfers ownership of each NUL-terminated string to us.
        let bytes = unsafe { CStr::from_ptr(p).to_bytes().to_owned() };
        unsafe { release(p) };
        Ok(bytes)
    };
    // This backend silently selects its own CPU path on unsupported systems.
    // Check the actual device before advertising Vulkan to the UI.
    // Hash the large ASR checkpoint while the tiny verified VAD probes Vulkan.
    // Neither native load may run until its own digest has matched.
    std::thread::scope(|scope| -> Result<()> {
        let verified = scope.spawn(|| {
            verify(
                ASR,
                ASR_BYTES,
                "1b9c613fe3b058895885105e696c203a1a0b47c37eace80d18b51e20dcdc5ffd",
            )
        });
        verify(
            VAD,
            VAD_BYTES,
            "8160489282352accc0e95925c2f6bf3d76fb8f7bccdce5c7e46808cb15e8443c",
        )?;
        let vad = open(VAD)?;
        let silence = [0f32; 16000];
        let result = unsafe { detect(vad, silence.as_ptr(), 16000, 16000, std::ptr::null()) };
        let result = take(result);
        unsafe { free(vad) };
        let probe: serde_json::Value = serde_json::from_slice(&result?)?;
        ensure!(
            probe["backend"] == "Vulkan0",
            tr("Vulkan0 unavailable", "Vulkan0 no disponible")
        );
        verified.join().map_err(|_| {
            anyhow::anyhow!(tr("Model check interrupted", "Verificación interrumpida"))
        })?
    })?;
    let ctx = open(ASR)?;
    let result = (|| -> Result<()> {
        wire.write_all(b"VK11")?;
        loop {
            let mut len = [0; 4];
            match wire.read_exact(&mut len) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(()),
                Err(e) => return Err(e.into()),
            }
            let n = u32::from_le_bytes(len) as usize;
            ensure!(
                (1..=LIMIT).contains(&n),
                tr("Invalid audio frame", "Bloque de audio no válido")
            );
            let mut bytes = vec![0; n * 4];
            wire.read_exact(&mut bytes)?;
            let samples = bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|b| f32::from_le_bytes(*b))
                .collect::<Vec<_>>();
            let text = take(unsafe { transcribe(ctx, samples.as_ptr(), n as i32, 16000, 0) })?;
            ensure!(
                text.len() <= 65536,
                tr("Response too large", "Respuesta demasiado grande")
            );
            wire.write_all(&(text.len() as u32).to_le_bytes())?;
            wire.write_all(&text)?;
        }
    })();
    unsafe { free(ctx) };
    result
}
