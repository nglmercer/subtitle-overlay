//! One session owns one llama-server, shared across translation directions.
//! Never put the child in the desktop's warm Marian cache.
use crate::{
    config::{target_language, Config, Gpu},
    i18n::tr,
    models,
};
use anyhow::{ensure, Context, Result};
use std::{
    net::TcpListener,
    path::Path,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

fn prompt(target: &str, text: &str) -> Result<String> {
    let (_, name) = target_language(target).context(tr(
        "Unknown target language",
        "Idioma de destino desconocido",
    ))?;
    Ok(format!("Translate to {name}: {text}"))
}

fn parse_response(body: &str) -> Result<String> {
    let response: serde_json::Value = serde_json::from_str(body)?;
    let content = response["choices"][0]["message"]["content"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .context(tr(
            "Missing translation in response",
            "Falta la traducción en la respuesta",
        ))?;
    Ok(content.to_owned())
}

struct Server {
    child: Child,
    url: String,
    _files: tempfile::TempDir,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn client(seconds: u64) -> ureq::Agent {
    // Captions must stay on loopback even with an HTTP proxy configured.
    ureq::Agent::config_builder()
        .proxy(None)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(seconds)))
        .build()
        .into()
}

impl Server {
    fn start(root: &Path, gpu: bool, active: &dyn Fn() -> bool) -> Result<Self> {
        let files = models::llama_binary(root, gpu)?;
        let bin = files.path().join("llama-b7400");
        let port = TcpListener::bind(("127.0.0.1", 0))?.local_addr()?.port();
        let child = Command::new(bin.join("llama-server"))
            .env("LD_LIBRARY_PATH", &bin)
            .args([
                "--host",
                "127.0.0.1",
                "--port",
                &port.to_string(),
                "--alias",
                "hymt",
                "-ngl",
                if gpu { "99" } else { "0" },
                "-c",
                "2048",
                "-np",
                "1",
                "-m",
            ])
            .arg(root.join(models::GGUF))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        let mut server = Self {
            child,
            url: format!("http://127.0.0.1:{port}"),
            _files: files,
        };
        let http = client(1);
        let deadline = Instant::now() + Duration::from_secs(60);
        while active() && Instant::now() < deadline {
            if let Some(status) = server.child.try_wait()? {
                anyhow::bail!("llama-server · {status}");
            }
            if http
                .get(format!("{}/health", server.url))
                .call()
                .is_ok_and(|r| r.status().is_success())
            {
                return Ok(server);
            }
            thread::sleep(Duration::from_millis(100));
        }
        anyhow::bail!(
            "{}",
            tr(
                "llama-server startup cancelled or timed out",
                "Inicio de llama-server cancelado o agotado"
            )
        )
    }

    fn complete(&mut self, prompt: &str) -> Result<String> {
        ensure!(self.child.try_wait()?.is_none(), "llama-server");
        let request = serde_json::json!({
            "model":"hymt",
            "messages":[{"role":"user","content":prompt}],
            "temperature":0,
            "max_tokens":256
        });
        let mut response = client(15)
            .post(format!("{}/v1/chat/completions", self.url))
            .header("Content-Type", "application/json")
            .send(request.to_string())?;
        parse_response(&response.body_mut().read_to_string()?)
    }
}

pub struct Translator<'a> {
    server: Server,
    restart: Option<Box<dyn FnOnce() -> Result<Server> + 'a>>,
    active: &'a dyn Fn() -> bool,
    target: &'static str,
}

impl<'a> Translator<'a> {
    pub fn open(cfg: &'a Config, active: &'a dyn Fn() -> bool) -> Result<Self> {
        let server = Self::launch(cfg, active)
            .context(tr("Could not start HY-MT", "No se pudo iniciar HY-MT"))?;
        Ok(Self {
            server,
            restart: Some(Box::new(move || Self::launch(cfg, active))),
            active,
            target: target_language(&cfg.translation.target_lang).map_or("en", |(code, _)| code),
        })
    }

    fn launch(cfg: &Config, active: &dyn Fn() -> bool) -> Result<Server> {
        models::check(&cfg.models, models::GGUF)?;
        let start = |gpu| Server::start(&cfg.models, gpu, active);
        match cfg.translation.gpu {
            Gpu::Enabled(gpu) => start(gpu),
            Gpu::Auto => start(true).or_else(|e| if active() { start(false) } else { Err(e) }),
        }
    }

    pub fn set_direction(&mut self, direction: &'static str) {
        self.target = match direction {
            "en-es" => "es",
            "es-en" => "en",
            code => code,
        };
    }

    pub fn translate(&mut self, text: &str) -> Result<String> {
        let prompt = prompt(self.target, text)?;
        let result = self.server.complete(&prompt);
        if result.is_err() && self.server.child.try_wait()?.is_some() && (self.active)() {
            let message = tr(
                "llama-server stopped after one restart",
                "llama-server se detuvo tras un reinicio",
            );
            let restart = self.restart.take().context(message)?;
            self.server = restart().context(tr(
                "Could not restart llama-server",
                "No se pudo reiniciar llama-server",
            ))?;
            return self.server.complete(&prompt).context(tr(
                "Translation failed after restarting llama-server",
                "Falló la traducción tras reiniciar llama-server",
            ));
        }
        result.context(tr(
            "HY-MT translation failed",
            "Falló la traducción con HY-MT",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retries_one_dead_child_and_sends_chat_json() -> Result<()> {
        use std::io::{BufRead, BufReader, Read, Write};
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let url = format!("http://{}", listener.local_addr()?);
        let make_server = || -> Result<Server> {
            Ok(Server {
                url: url.clone(),
                _files: tempfile::tempdir()?,
                child: Command::new("sleep").arg("30").spawn()?,
            })
        };
        let mut mt = Translator {
            server: make_server()?,
            restart: Some(Box::new(make_server)),
            active: &|| true,
            target: "fr",
        };
        let crash = |server: &mut Server| -> Result<()> {
            server.child.kill()?;
            server.child.wait()?;
            Ok(())
        };
        crash(&mut mt.server)?;
        let http = thread::spawn(move || -> Result<()> {
            let (mut stream, _) = listener.accept()?;
            let mut reader = BufReader::new(&stream);
            let mut headers = reader
                .by_ref()
                .lines()
                .map_while(Result::ok)
                .take_while(|s| !s.is_empty());
            assert_eq!(
                headers.next().unwrap(),
                "POST /v1/chat/completions HTTP/1.1"
            );
            let length: usize = headers
                .find_map(|s| {
                    s.to_lowercase()
                        .strip_prefix("content-length: ")?
                        .parse()
                        .ok()
                })
                .unwrap();
            // Consume any remaining headers before reading the JSON body.
            headers.for_each(drop);
            let mut bytes = vec![0; length];
            reader.read_exact(&mut bytes)?;
            let request: serde_json::Value = serde_json::from_slice(&bytes)?;
            assert_eq!(request["messages"][0]["content"], "Translate to French: Hi");
            let body = r#"{"choices":[{"message":{"content":"Salut"}}]}"#;
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )?;
            Ok(())
        });
        assert_eq!(mt.translate("Hi")?, "Salut");
        http.join().unwrap()?;
        crash(&mut mt.server)?;
        assert!(mt.translate("Hi").is_err());
        Ok(())
    }

    #[test]
    fn builds_prompt() -> Result<()> {
        assert_eq!(
            prompt("fr", "Hola: ¿qué tal?")?,
            "Translate to French: Hola: ¿qué tal?"
        );
        assert!(prompt("unknown", "").is_err());
        Ok(())
    }
    #[test]
    fn parses_chat_completion() -> Result<()> {
        assert_eq!(
            parse_response(r#"{"choices":[{"message":{"content":"  你好 "}}]}"#)?,
            "你好"
        );
        for body in [
            "",
            "{}",
            r#"{"choices":[]}"#,
            r#"{"choices":[{"message":{"content":" "}}]}"#,
        ] {
            assert!(parse_response(body).is_err());
        }
        Ok(())
    }
}
