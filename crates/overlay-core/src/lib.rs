use serde::{Deserialize, Serialize};
use std::{os::fd::BorrowedFd, time::Duration};
use thiserror::Error;

#[derive(Debug, Error, Clone)]
pub enum Error {
    #[error("backend unavailable: {0}")]
    BackendUnavailable(String),
    #[error("missing protocol: {0}")]
    MissingProtocol(String),
    #[error("ARGB compositing unavailable")]
    TransparencyUnavailable,
    #[error("output unavailable")]
    OutputUnavailable,
    #[error("invalid caption or style")]
    InvalidCaption,
    #[error("resource limit exceeded")]
    ResourceLimit,
    #[error("busy")]
    Busy,
    #[error("overlay closed")]
    Closed,
    #[error("display failure: {0}")]
    NativeFailure(String),
}
pub type Result<T> = std::result::Result<T, Error>;
pub fn native(e: impl std::fmt::Display) -> Error {
    Error::NativeFailure(e.to_string())
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum OutputTarget {
    #[default]
    All,
    Primary,
    Id(String),
    /// Follow a named connector across output removal or a new display connection.
    Name(String),
}

#[derive(Clone, Debug, Serialize, PartialEq)]
/// Logical geometry, device scale and connection-local monitor identity.
pub struct OutputInfo {
    pub id: String,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    pub primary: bool,
}
impl OutputInfo {
    pub fn matches(&self, target: &OutputTarget) -> bool {
        match target {
            OutputTarget::All => true,
            OutputTarget::Primary => self.primary,
            OutputTarget::Id(id) => id == &self.id,
            OutputTarget::Name(name) => name == &self.name,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Placement {
    TopCenter,
    Center,
    #[default]
    BottomCenter,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Alignment {
    Left,
    #[default]
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Overflow {
    #[default]
    Wrap,
    Shrink,
}

/// Colors are straight alpha 0xAARRGGBB. All sizes are in logical pixels.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CaptionStyle {
    pub family: String,
    pub font_size: f32,
    pub weight: u16,
    pub foreground: u32,
    pub background: u32,
    pub outline: u32,
    pub outline_width: u32,
    pub shadow: u32,
    pub shadow_offset: u32,
    pub line_spacing: f32,
    pub max_width: u32,
    pub margin: u32,
    pub max_lines: u32,
    pub overflow: Overflow,
    pub min_font_size: f32,
    pub alignment: Alignment,
}
impl Default for CaptionStyle {
    fn default() -> Self {
        Self {
            family: String::new(),
            font_size: 32.,
            weight: 600,
            foreground: 0xffffffff,
            background: 0,
            outline: 0xff101010,
            outline_width: 2,
            shadow: 0,
            shadow_offset: 2,
            line_spacing: 1.3,
            max_width: 1200,
            margin: 48,
            max_lines: 4,
            overflow: Overflow::Wrap,
            min_font_size: 14.0,
            alignment: Alignment::Center,
        }
    }
}
impl CaptionStyle {
    pub fn validate(&self) -> Result<()> {
        if !(6.0..=160.0).contains(&self.font_size)
            || !(6.0..=160.0).contains(&self.min_font_size)
            || !(1.0..=3.).contains(&self.line_spacing)
            || !(1..=1000).contains(&self.weight)
            || self.family.len() > 256
            || self.margin > 4096
            || !(32..=8192).contains(&self.max_width)
            || !(1..=16).contains(&self.max_lines)
            || self.outline_width > 8
            || self.shadow_offset > 16
        {
            return Err(Error::InvalidCaption);
        }
        Ok(())
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
/// A color override for a nonempty, half-open UTF-8 byte range.
/// Spans must be sorted by start offset and must not overlap.
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub color: u32,
}
pub type CaptionId = String;
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
/// A complete replacement for one ID, with optional style and expiration.
pub struct Caption {
    pub id: CaptionId,
    pub text: String,
    #[serde(default)]
    pub placement: Placement,
    pub style: Option<CaptionStyle>,
    #[serde(default)]
    pub spans: Vec<Span>,
    pub ttl: Option<Duration>,
}
impl Caption {
    pub fn new(id: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            placement: Placement::default(),
            style: None,
            spans: vec![],
            ttl: None,
        }
    }
    pub fn placement(mut self, p: Placement) -> Self {
        self.placement = p;
        self
    }
    pub fn ttl(mut self, d: Duration) -> Self {
        self.ttl = Some(d);
        self
    }
    pub fn validate(&self) -> Result<()> {
        if self.id.is_empty()
            || self.id.len() > 128
            || self.text.len() > 16384
            || self.spans.len() > 256
            || self.ttl.is_some_and(|t| t > Duration::from_secs(86400))
        {
            return Err(Error::InvalidCaption);
        }
        let mut last = 0;
        for s in &self.spans {
            if s.start < last || s.start >= s.end || self.text.get(s.start..s.end).is_none() {
                return Err(Error::InvalidCaption);
            }
            last = s.end;
        }
        if let Some(style) = &self.style {
            style.validate()?
        }
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub struct Frame {
    pub output: String,
    pub id: String,
    pub placement: Placement,
    pub margin: u32,
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    pub pixels: std::sync::Arc<Vec<u8>>,
    pub missing_glyphs: usize,
}
impl Frame {
    pub fn logical_size(&self) -> (u32, u32) {
        (
            (self.width as f32 / self.scale).round() as u32,
            (self.height as f32 / self.scale).round() as u32,
        )
    }
}
pub trait Backend {
    fn name(&self) -> &'static str;
    fn outputs(&self) -> &[OutputInfo];
    fn fd(&self) -> Option<BorrowedFd<'_>>;
    /// Process ready display events. Return true when output geometry has changed.
    fn dispatch(&mut self) -> Result<bool>;
    fn present(&mut self, frames: &[Frame]) -> Result<()>;
}
