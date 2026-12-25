//! Shared read-only navigation contract for the desktop frontends.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Page {
    #[default]
    Overview,
    Agents,
    Tasks,
    System,
    Events,
    Settings,
}

impl Page {
    pub const ALL: [Self; 6] = [
        Self::Overview,
        Self::Agents,
        Self::Tasks,
        Self::System,
        Self::Events,
        Self::Settings,
    ];
    pub const fn key(self) -> &'static str {
        match self {
            Self::Overview => "overview",
            Self::Agents => "agents",
            Self::Tasks => "tasks",
            Self::System => "system",
            Self::Events => "events",
            Self::Settings => "settings",
        }
    }
    pub const fn title(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Agents => "Agents",
            Self::Tasks => "Tasks",
            Self::System => "System",
            Self::Events => "Events",
            Self::Settings => "Settings",
        }
    }
    pub const fn description(self) -> &'static str {
        match self {
            Self::Overview => "A local preview of your personal agent workspace.",
            Self::Agents => "Example agent identities and their displayed availability.",
            Self::Tasks => "Filter example tasks and inspect lifecycle details.",
            Self::System => "Illustrative resource values, not measurements of this device.",
            Self::Events => "Illustrative history, not a persistent audit log.",
            Self::Settings => "Connection and capability availability in the preview.",
        }
    }
}

pub const DATA_SOURCE: &str = "SYNTHETIC DEMO";
pub const CONNECTION: &str = "Manager not connected";
pub const REAL_OPERATIONS: &str = "Real operations unavailable";

#[derive(Debug, Default)]
pub struct Workbench {
    page: Page,
}

impl Workbench {
    pub fn page(&self) -> Page {
        self.page
    }
    pub fn navigate(&mut self, page: Page) {
        self.page = page;
    }
}
