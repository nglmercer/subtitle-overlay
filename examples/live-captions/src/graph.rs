//! Small ONNX opset 17 writer for the Marian checkpoints. Tensor data stays
//! in the original safetensors file via ONNX external_data byte ranges.
use crate::i18n::tr;
use anyhow::{ensure, Context, Result};
use prost::Message;
use serde::Deserialize;
use std::{io::Read, path::Path};

#[derive(Message)]
struct Model {
    #[prost(int64, tag = "1")]
    ir: i64,
    #[prost(message, required, tag = "7")]
    graph: Graph,
    #[prost(message, repeated, tag = "8")]
    opsets: Vec<Opset>,
}
#[derive(Message)]
struct Opset {
    #[prost(int64, tag = "2")]
    version: i64,
}
#[derive(Message)]
struct Graph {
    #[prost(message, repeated, tag = "1")]
    nodes: Vec<Node>,
    #[prost(string, tag = "2")]
    name: String,
    #[prost(message, repeated, tag = "5")]
    weights: Vec<Weight>,
    #[prost(message, repeated, tag = "11")]
    inputs: Vec<Port>,
    #[prost(message, repeated, tag = "12")]
    outputs: Vec<Port>,
}
#[derive(Message)]
struct Node {
    #[prost(string, repeated, tag = "1")]
    inputs: Vec<String>,
    #[prost(string, repeated, tag = "2")]
    outputs: Vec<String>,
    #[prost(string, tag = "4")]
    op: String,
    #[prost(message, repeated, tag = "5")]
    attrs: Vec<Attr>,
}
#[derive(Message)]
struct Attr {
    #[prost(string, tag = "1")]
    name: String,
    #[prost(int64, optional, tag = "3")]
    value: Option<i64>,
    #[prost(int64, repeated, tag = "8")]
    values: Vec<i64>,
    #[prost(int32, tag = "20")]
    kind: i32,
}
#[derive(Message)]
struct Weight {
    #[prost(int64, repeated, tag = "1")]
    dims: Vec<i64>,
    #[prost(int32, tag = "2")]
    dtype: i32,
    #[prost(string, tag = "8")]
    name: String,
    #[prost(bytes, tag = "9")]
    data: Vec<u8>,
    #[prost(message, repeated, tag = "13")]
    external: Vec<Entry>,
    #[prost(int32, tag = "14")]
    location: i32,
}
#[derive(Message)]
struct Entry {
    #[prost(string, tag = "1")]
    key: String,
    #[prost(string, tag = "2")]
    value: String,
}
#[derive(Message)]
struct Port {
    #[prost(string, tag = "1")]
    name: String,
    #[prost(message, required, tag = "2")]
    ty: Type,
}
#[derive(Message)]
struct Type {
    #[prost(message, required, tag = "1")]
    tensor: Tensor,
}
#[derive(Message)]
struct Tensor {
    #[prost(int32, tag = "1")]
    dtype: i32,
    #[prost(message, required, tag = "2")]
    shape: Shape,
}
#[derive(Message)]
struct Shape {
    #[prost(message, repeated, tag = "1")]
    dims: Vec<Dim>,
}
#[derive(Message)]
struct Dim {
    #[prost(int64, optional, tag = "1")]
    size: Option<i64>,
}
fn port(name: &str, dtype: i32, dims: &[i64]) -> Port {
    Port {
        name: name.into(),
        ty: Type {
            tensor: Tensor {
                dtype,
                shape: Shape {
                    dims: dims
                        .iter()
                        .map(|n| Dim {
                            size: (*n > 0).then_some(*n),
                        })
                        .collect(),
                },
            },
        },
    }
}
#[derive(Deserialize)]
pub struct Config {
    pub d_model: i64,
    pub vocab_size: i64,
    pub decoder_start_token_id: i64,
    pub eos_token_id: i64,
    encoder_layers: usize,
    pub decoder_layers: usize,
    encoder_attention_heads: i64,
    decoder_attention_heads: i64,
    activation_function: String,
    model_type: String,
    scale_embedding: bool,
}
#[derive(Deserialize)]
struct Header {
    dtype: String,
    shape: Vec<i64>,
    data_offsets: [u64; 2],
}
impl Graph {
    fn op(&mut self, op: &str, inputs: &[&str]) -> String {
        let out = format!("v{}", self.nodes.len());
        self.nodes.push(Node {
            inputs: inputs.iter().map(|i| i.to_string()).collect(),
            outputs: vec![out.clone()],
            op: op.into(),
            attrs: vec![],
        });
        out
    }
    fn attr(&mut self, name: &str, n: i64) {
        self.nodes.last_mut().unwrap().attrs.push(Attr {
            name: name.into(),
            kind: 2,
            value: Some(n),
            ..Default::default()
        });
    }
    fn perm(&mut self, x: &str, axes: &[i64]) -> String {
        let y = self.op("Transpose", &[x]);
        self.nodes.last_mut().unwrap().attrs.push(Attr {
            name: "perm".into(),
            kind: 7,
            values: axes.to_vec(),
            ..Default::default()
        });
        y
    }
    fn shape(&mut self, name: &str, values: &[i64]) {
        self.weights.push(Weight {
            name: name.into(),
            dims: vec![values.len() as i64],
            dtype: 7,
            data: values.iter().flat_map(|v| v.to_le_bytes()).collect(),
            ..Default::default()
        });
    }
    fn scalar(&mut self, name: &str, value: f32) {
        self.weights.push(Weight {
            name: name.into(),
            dtype: 1,
            data: value.to_le_bytes().to_vec(),
            ..Default::default()
        });
    }
    fn linear(&mut self, x: &str, p: &str) -> String {
        let out = self.op("Gemm", &[x, &format!("{p}.weight"), &format!("{p}.bias")]);
        self.attr("transB", 1);
        out
    }
    fn residual(&mut self, x: &str, y: &str, norm: &str) -> String {
        let sum = self.op("Add", &[x, y]);
        self.op(
            "LayerNormalization",
            &[&sum, &format!("{norm}.weight"), &format!("{norm}.bias")],
        )
    }
    fn heads(&mut self, x: &str, p: &str, axes: &[i64]) -> String {
        let x = self.linear(x, p);
        let x = self.op("Reshape", &[&x, "heads"]);
        self.perm(&x, axes)
    }
    fn attention(&mut self, x: &str, p: &str) -> String {
        let q = self.heads(x, &format!("{p}.q_proj"), &[1, 0, 2]);
        let q = self.op("Mul", &[&q, "scale"]);
        let k = self.heads(x, &format!("{p}.k_proj"), &[1, 2, 0]);
        let v = self.heads(x, &format!("{p}.v_proj"), &[1, 0, 2]);
        let scores = self.op("MatMul", &[&q, &k]);
        let probs = self.op("Softmax", &[&scores]);
        let y = self.op("MatMul", &[&probs, &v]);
        let y = self.perm(&y, &[1, 0, 2]);
        let y = self.op("Reshape", &[&y, "merged"]);
        let y = self.linear(&y, &format!("{p}.out_proj"));
        self.residual(x, &y, &format!("{p}_layer_norm"))
    }
    fn concat(&mut self, values: &[String], axis: i64) -> String {
        let value = self.op(
            "Concat",
            &values.iter().map(String::as_str).collect::<Vec<_>>(),
        );
        self.attr("axis", axis);
        value
    }
    // The encoder supplies cross-attention keys and values once per sentence.
    // For each active beam, attend to the cached prefix and exactly one new token.
    fn step(
        &mut self,
        x: &str,
        p: &str,
        layer: usize,
        mut present: Option<&mut Vec<String>>,
    ) -> String {
        let q = self.linear(x, &format!("{p}.q_proj"));
        let q = self.op("Reshape", &[&q, "query"]);
        let q = self.op("Mul", &[&q, "scale"]);
        let mut kv = Vec::new();
        for (idx, letter) in ["k", "v"].iter().enumerate() {
            let slot = format!("slot{}", layer * 2 + idx);
            let matrix = if let Some(ref mut cache) = present {
                let prev = self.op("Gather", &["past", &slot]);
                self.attr("axis", 2);
                let projection = self.linear(x, &format!("{p}.{letter}_proj"));
                let current = self.op("Reshape", &[&projection, "single"]);
                cache.push(projection);
                let history = self.concat(&[prev, current], 1);
                let heads = self.op("Reshape", &[&history, "history"]);
                self.perm(
                    &heads,
                    if idx == 0 {
                        &[0, 2, 3, 1]
                    } else {
                        &[0, 2, 1, 3]
                    },
                )
            } else {
                let memory = self.op("Gather", &["memory", &slot]);
                self.attr("axis", 1);
                let heads = self.op("Reshape", &[&memory, "heads"]);
                self.perm(&heads, if idx == 0 { &[1, 2, 0] } else { &[1, 0, 2] })
            };
            kv.push(matrix);
        }
        let scores = self.op("MatMul", &[&q, &kv[0]]);
        let probs = self.op("Softmax", &[&scores]);
        let y = self.op("MatMul", &[&probs, &kv[1]]);
        let y = self.op("Reshape", &[&y, "merged"]);
        let y = self.linear(&y, &format!("{p}.out_proj"));
        self.residual(x, &y, &format!("{p}_layer_norm"))
    }
    fn build(mut self, c: &Config, decode: bool) -> Model {
        let d = c.d_model;
        let heads = if decode {
            c.decoder_attention_heads
        } else {
            c.encoder_attention_heads
        };
        self.shape("heads", &[-1, heads, d / heads]);
        self.shape("merged", &[-1, d]);
        self.scalar("scale", 1. / ((d / heads) as f32).sqrt());
        self.scalar("embedding", (d as f32).sqrt());
        self.inputs = vec![port("ids", 7, &[-1]), port("positions", 1, &[-1, d])];
        let slots = 2 * c.decoder_layers as i64;
        let mut present = Vec::new();
        if decode {
            self.inputs.extend([
                port("memory", 1, &[-1, slots, d]),
                port("past", 1, &[-1, -1, slots, d]),
            ]);
            self.shape("query", &[-1, heads, 1, d / heads]);
            self.shape("single", &[-1, 1, 1, d]);
            self.shape("history", &[0, -1, heads, d / heads]);
            for slot in 0..slots {
                self.shape(&format!("slot{slot}"), &[slot]);
            }
        }
        let shared = "model.shared.weight";
        let x = self.op("Gather", &[shared, "ids"]);
        let x = self.op("Mul", &[&x, "embedding"]);
        let mut x = self.op("Add", &[&x, "positions"]);
        for i in 0..if decode {
            c.decoder_layers
        } else {
            c.encoder_layers
        } {
            let p = format!("model.{}.layers.{i}", self.name);
            if decode {
                x = self.step(&x, &format!("{p}.self_attn"), i, Some(&mut present));
                x = self.step(&x, &format!("{p}.encoder_attn"), i, None);
            } else {
                x = self.attention(&x, &format!("{p}.self_attn"));
            }
            let y = self.linear(&x, &format!("{p}.fc1"));
            let y = if c.activation_function == "relu" {
                self.op("Relu", &[&y])
            } else {
                let gate = self.op("Sigmoid", &[&y]);
                self.op("Mul", &[&y, &gate])
            };
            let y = self.linear(&y, &format!("{p}.fc2"));
            x = self.residual(&x, &y, &format!("{p}.final_layer_norm"));
        }
        if decode {
            x = self.op("Gemm", &[&x, shared, "final_logits_bias"]);
            self.attr("transB", 1);
            self.outputs.push(port(&x, 1, &[-1, c.vocab_size]));
        } else {
            for i in 0..c.decoder_layers {
                for proj in ["k", "v"] {
                    present.push(self.linear(
                        &x,
                        &format!("model.decoder.layers.{i}.encoder_attn.{proj}_proj"),
                    ));
                }
            }
        }
        let cache = self.concat(&present, 1);
        self.outputs.push(port(&cache, 1, &[-1, slots * d]));
        Model {
            ir: 8,
            graph: self,
            opsets: vec![Opset { version: 17 }],
        }
    }
}
pub fn export(dir: &Path) -> Result<()> {
    let cfg: Config = serde_json::from_slice(&std::fs::read(dir.join("config.json"))?)?;
    ensure!(
        cfg.model_type == "marian"
            && cfg.scale_embedding
            && matches!(cfg.activation_function.as_str(), "swish" | "relu")
            && matches!(cfg.d_model, 512 | 1024)
            && cfg.encoder_layers <= 12
            && cfg.decoder_layers <= 12
            && cfg.encoder_attention_heads > 0
            && cfg.decoder_attention_heads > 0,
        tr(
            "Unsupported Marian architecture",
            "Arquitectura Marian incompatible"
        )
    );
    let mut file = std::fs::File::open(dir.join("model.safetensors"))?;
    let mut len = [0; 8];
    file.read_exact(&mut len)?;
    let n = u64::from_le_bytes(len);
    ensure!(
        n < 1 << 20,
        tr(
            "Safetensors header too large",
            "Cabecera de safetensors demasiado grande"
        )
    );
    let mut header = vec![0; n as usize];
    file.read_exact(&mut header)?;
    let data: std::collections::BTreeMap<String, serde_json::Value> =
        serde_json::from_slice(&header)?;
    let available = file.metadata()?.len().saturating_sub(n + 8);
    for name in ["encoder", "decoder"] {
        let prefix = format!("model.{name}.");
        let mut g = Graph {
            name: name.into(),
            ..Default::default()
        };
        for (key, v) in &data {
            let cross =
                key.contains(".encoder_attn.k_proj.") || key.contains(".encoder_attn.v_proj.");
            let owned = if cross {
                name == "encoder"
            } else {
                key.starts_with(&prefix)
            };
            if !owned
                && key != "model.shared.weight"
                && !(name == "decoder" && key == "final_logits_bias")
            {
                continue;
            }
            let h: Header = serde_json::from_value(v.clone())?;
            let [start, end] = h.data_offsets;
            ensure!(
                h.dtype == "F32" && end > start && end <= available,
                "{} · {key}",
                tr("Invalid model tensor", "Tensor de modelo no válido")
            );
            let external = [
                ("location", "model.safetensors".into()),
                ("offset", (8 + n + start).to_string()),
                ("length", (end - start).to_string()),
            ]
            .into_iter()
            .map(|(key, value)| Entry {
                key: key.into(),
                value,
            })
            .collect();
            g.weights.push(Weight {
                name: key.clone(),
                dims: h.shape,
                dtype: 1,
                location: 1,
                external,
                ..Default::default()
            });
        }
        let model = g.build(&cfg, name == "decoder");
        let output = dir.join(format!("{name}.onnx"));
        let data = model.encode_to_vec();
        if output
            .metadata()
            .is_ok_and(|m| m.len() == data.len() as u64)
            && std::fs::read(&output)? == data
        {
            continue;
        }
        let temp = tempfile::NamedTempFile::new_in(dir)?;
        std::fs::write(temp.path(), data)?;
        temp.persist(output).context(tr(
            "Could not save ONNX graph",
            "No se pudo guardar el grafo ONNX",
        ))?;
    }
    Ok(())
}

// Preserve every field outside the selected length-delimited ONNX messages.
// In particular, decoding a Fluid graph as our small Marian Graph would lose
// constants, custom domains, metadata and symbolic dimensions.
fn rewrite(
    mut bytes: &[u8],
    field: u32,
    mut map: impl FnMut(&[u8]) -> Result<Vec<u8>>,
) -> Result<Vec<u8>> {
    use prost::encoding::{
        decode_key, decode_varint, encode_key, encode_varint, skip_field, WireType,
    };
    let mut out = Vec::with_capacity(bytes.len());
    while !bytes.is_empty() {
        let before = bytes;
        let (tag, wire) = decode_key(&mut bytes)?;
        if tag == field && wire == WireType::LengthDelimited {
            let n = usize::try_from(decode_varint(&mut bytes)?)?;
            let (chunk, rest) = bytes.split_at_checked(n).context(tr(
                "Invalid ONNX field length",
                "Longitud de campo ONNX no válida",
            ))?;
            bytes = rest;
            let next = map(chunk)?;
            encode_key(tag, wire, &mut out);
            encode_varint(next.len() as u64, &mut out);
            out.extend(next);
        } else {
            skip_field(wire, tag, &mut bytes, Default::default())?;
            out.extend_from_slice(&before[..before.len() - bytes.len()]);
        }
    }
    Ok(out)
}

/// Request MLAS INT8 arithmetic on the pinned Fluid MatMulNBits operators.
/// Other nodes and the external weight data remain byte-for-byte unchanged.
pub fn fast_speech(model: &[u8], expected: usize) -> Result<Vec<u8>> {
    #[derive(Message)]
    struct Op {
        #[prost(string, tag = "4")]
        name: String,
        #[prost(string, tag = "7")]
        domain: String,
    }
    let extra = Node {
        attrs: vec![Attr {
            name: "accuracy_level".into(),
            kind: 2,
            value: Some(4),
            ..Default::default()
        }],
        ..Default::default()
    }
    .encode_to_vec();
    let mut changed = 0;
    let data = rewrite(model, 7, |graph| {
        rewrite(graph, 1, |node| {
            let op = Op::decode(node)?;
            let mut data = node.to_vec();
            if op.domain == "com.microsoft" && op.name == "MatMulNBits" {
                data.extend_from_slice(&extra);
                changed += 1;
            }
            Ok(data)
        })
    })?;
    ensure!(
        changed == expected,
        tr("Unexpected Fluid graph", "Grafo de Fluid inesperado")
    );
    Ok(data)
}
