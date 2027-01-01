//! Shared by the overlay and the standalone settings window.
#[derive(Debug, Default, Clone, Copy, Eq, PartialEq)]
#[repr(usize)]
pub enum Idle {
    #[default]
    Blank,
    Home,
    Hide,
    Clock,
}

impl Idle {
    pub const ALL: [Self; 4] = [Self::Blank, Self::Home, Self::Hide, Self::Clock];
    pub const fn label(self) -> &'static str {
        match self {
            Self::Blank => "Blank",
            Self::Home => "Home",
            Self::Hide => "Hide",
            Self::Clock => "Clock",
        }
    }
    pub fn parse(value: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|mode| mode.label().eq_ignore_ascii_case(value.trim()))
            .unwrap_or_default()
    }
}
