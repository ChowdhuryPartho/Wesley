//! Wesley model layer.
//!
//! The seam where any model meets the device. Nothing here trusts a
//! model: a provider can only *propose*, and every proposal becomes a
//! typed, bounds-checked, risk-classified [`Action`] through the
//! protocol parser in [`protocol`] before it may reach the queue.
//!
//! Design rules:
//! - The core never imports a concrete provider; providers are wired in
//!   behind [`ModelProvider`] and looked up through [`Registry`].
//! - A model's confidence is never authorization. Risk classification
//!   lives with the action, not with the model's opinion.
//! - The protocol is grammar-tight: malformed model output is rejected,
//!   never "best-effort interpreted". FlashCUA constrains its own
//!   served model with a grammar; Wesley holds that property for every
//!   provider by validating at this layer instead.

pub mod protocol;
pub mod rate_limit;
pub mod streaming;

/// What one provider can and cannot do. Model selection consults this;
/// it can never widen what a proposed action may do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Capabilities {
    pub vision_input: bool,
    pub streaming: bool,
    pub structured_output: bool,
    pub cancellation: bool,
    pub local_inference: bool,
    /// Prompt context budget in tokens, 0 when unknown.
    pub max_context_tokens: u32,
    /// Maximum screenshots per prompt the provider accepts.
    pub max_images_per_prompt: u32,
}

impl Default for Capabilities {
    fn default() -> Self {
        Self {
            vision_input: false,
            streaming: false,
            structured_output: false,
            cancellation: false,
            local_inference: false,
            max_context_tokens: 0,
            max_images_per_prompt: 1,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct ProviderError(pub &'static str);

impl std::fmt::Display for ProviderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}
impl std::error::Error for ProviderError {}

/// One screen observation handed to a provider. Frames arrive only
/// after the privacy gate allowed them; the provider layer adds no
/// second gate, it simply cannot see blocked frames at all.
#[derive(Debug, Clone)]
pub struct Observation {
    /// Monotonic capture id, used to reject actions aimed at stale frames.
    pub frame_id: u64,
    pub width: u32,
    pub height: u32,
    /// Privacy-safe textual summary of the screen (already scrubbed).
    pub description: String,
}

/// The context a provider needs to propose the next action.
#[derive(Debug, Clone)]
pub struct ActionContext {
    pub task: String,
    pub observation: Observation,
    /// What the last executed action was, so the model does not repeat
    /// it against an unchanged screen.
    pub last_action: Option<String>,
    pub last_verified: Option<String>,
}

/// A model's proposal: opaque text until it survives the protocol
/// parser. Providers never return parsed actions directly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionProposal {
    pub provider: String,
    pub raw: String,
}

/// The provider-agnostic contract. Concrete adapters (OpenAI-compatible
/// endpoints, local runtimes) implement this; the core holds
/// `dyn ModelProvider` behind the registry.
pub trait ModelProvider: Send + Sync {
    fn name(&self) -> &str;
    fn capabilities(&self) -> &Capabilities;

    /// Ask the model to read the current screen. Returns a short state
    /// read; heavy interpretation happens in propose_action.
    fn observe(&self, observation: &Observation) -> Result<String, ProviderError>;

    /// Ask the model for its next action as raw protocol text.
    fn propose_action(&self, context: &ActionContext) -> Result<ActionProposal, ProviderError>;

    /// Best-effort stop of an in-flight generation. Providers that
    /// cannot cancel report so via capabilities().
    fn cancel(&self, session: &str) -> Result<(), ProviderError>;
}

/// Lookup of providers by name, with the active choice. Registered
/// providers are concrete objects the build wired in, not something
/// model output can influence.
#[derive(Default)]
pub struct Registry {
    providers: Vec<(String, Box<dyn ModelProvider>)>,
    active: Option<usize>,
}

impl std::fmt::Debug for Registry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Registry")
            .field(
                "providers",
                &self.providers.iter().map(|(n, _)| n).collect::<Vec<_>>(),
            )
            .field("active", &self.active)
            .finish()
    }
}

impl Registry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, provider: impl ModelProvider + 'static) {
        self.providers
            .push((provider.name().to_string(), Box::new(provider)));
        if self.active.is_none() {
            self.active = Some(0);
        }
    }

    pub fn active(&self) -> Option<&dyn ModelProvider> {
        self.active
            .and_then(|i| self.providers.get(i).map(|p| p.1.as_ref()))
    }

    pub fn set_active(&mut self, name: &str) -> Result<(), ProviderError> {
        let idx = self
            .providers
            .iter()
            .position(|(n, _)| n == name)
            .ok_or(ProviderError("no such provider"))?;
        self.active = Some(idx);
        Ok(())
    }

    pub fn names(&self) -> Vec<&str> {
        self.providers.iter().map(|(n, _)| n.as_str()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake {
        caps: Capabilities,
    }
    impl ModelProvider for Fake {
        fn name(&self) -> &str {
            "fake"
        }
        fn capabilities(&self) -> &Capabilities {
            &self.caps
        }
        fn observe(&self, _o: &Observation) -> Result<String, ProviderError> {
            Ok("a login screen".into())
        }
        fn propose_action(&self, _c: &ActionContext) -> Result<ActionProposal, ProviderError> {
            Ok(ActionProposal {
                provider: "fake".into(),
                raw: "\u{ab}tap!100,200\u{bb}".into(),
            })
        }
        fn cancel(&self, _s: &str) -> Result<(), ProviderError> {
            Ok(())
        }
    }

    #[test]
    fn registry_routes_and_refuses_unknown() {
        let mut r = Registry::new();
        assert!(r.active().is_none());
        r.register(Fake {
            caps: Capabilities::default(),
        });
        assert_eq!(r.names(), vec!["fake"]);
        assert_eq!(r.active().unwrap().name(), "fake");
        assert!(r.set_active("fake").is_ok());
        assert!(r.set_active("nope").is_err());
    }

    #[test]
    fn proposals_are_opaque_text_until_parsed() {
        let p = Fake {
            caps: Capabilities::default(),
        }
        .propose_action(&ActionContext {
            task: "open settings".into(),
            observation: Observation {
                frame_id: 1,
                width: 1080,
                height: 2400,
                description: "settings".into(),
            },
            last_action: None,
            last_verified: None,
        })
        .unwrap();
        assert_eq!(p.provider, "fake");
        assert!(p.raw.starts_with('\u{ab}'));
    }
}
