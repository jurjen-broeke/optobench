//! The workspaces, declared as data (design.md, Decided; corpus/interface/DESIGN.md): the
//! ribbon of each as tabs › sections › controls (a registry command, or an action of the
//! interface itself), and the Simulate workspace as a stepper with a primary command.
//! SolidCraft's planned plugin workspaces are host-drawn from such declarations, so these
//! can move over later; the drawing code does not.

use crate::add::Category;
use crate::theme::{self, Accent};

/// What a ribbon control does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    /// Runs a command of the registry (`optobench_commands`) by id.
    Command(&'static str),
    /// Does something in the interface itself.
    Action(Action),
}

/// The interface's own actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Open a design (a layout or a sidecar).
    Open,
    /// Read the open design again from disk.
    Reload,
    /// Fit the view to the scene.
    Fit,
    /// Look down the scene's z axis.
    Top,
    /// Look along +y.
    Front,
    /// Look along −x.
    Right,
    /// The isometric view.
    Isometric,
    /// Show or hide the traced rays.
    Rays,
    /// Colour the rays by their wavelength, or by how they ended.
    Colours,
    /// Choose filters to try, and rank their combinations.
    Combinations,
    /// Start a new layout at the path typed in the title bar.
    New,
    /// Put the file back as it was before the last edit.
    Undo,
    /// Take the selected entry out of the design.
    Remove,
    /// Add an item of a category to a layout.
    Add(Category),
    /// Tag the selected CAD body as a lens.
    TagLens,
    /// Tag the selected CAD body as a mirror reflecting on the face clicked.
    TagMirror,
    /// Write the last optimisation's suggested values into the design.
    Apply,
    /// Move or turn the selected layout item with handles in the view.
    Move,
    /// Trace the sidecar against the design open in SolidCraft, again after each change.
    Live,
    /// Make the last optimisation's values in the design open in SolidCraft.
    ApplyLive,
}

impl Action {
    /// Its label.
    pub fn label(self) -> &'static str {
        match self {
            Action::Open => "Open",
            Action::Reload => "Reload",
            Action::Fit => "Fit",
            Action::Top => "Top",
            Action::Front => "Front",
            Action::Right => "Right",
            Action::Isometric => "Isometric",
            Action::Rays => "Rays",
            Action::Colours => "Colour by Wavelength",
            Action::Combinations => "Filter Combinations",
            Action::New => "New",
            Action::Undo => "Undo",
            Action::Remove => "Remove",
            Action::Add(category) => category.name(),
            Action::TagLens => "Tag Lens",
            Action::TagMirror => "Tag Mirror",
            Action::Apply => "Apply",
            Action::Move => "Move",
            Action::Live => "Live",
            Action::ApplyLive => "Apply in SolidCraft",
        }
    }

    /// Its icon (`icons`).
    pub fn icon(self) -> &'static str {
        match self {
            Action::Open => "open",
            Action::Reload => "reload",
            Action::Fit => "fit",
            Action::Top => "top",
            Action::Front => "front",
            Action::Right => "right",
            Action::Isometric => "isometric",
            Action::Rays => "rays",
            Action::Colours => "rays",
            Action::Combinations => "curve",
            Action::New => "new",
            Action::Undo => "undo",
            Action::Remove => "remove",
            Action::Add(category) => category.icon(),
            Action::TagLens => "tag-lens",
            Action::TagMirror => "tag-mirror",
            Action::Apply => "apply",
            Action::Move => "move",
            Action::Live => "live",
            Action::ApplyLive => "apply-live",
        }
    }

    /// What it does, for its tooltip.
    pub fn summary(self) -> &'static str {
        match self {
            Action::Open => "open a design (a layout or a sidecar) chosen in a file dialog",
            Action::Reload => "read the design again from disk",
            Action::Fit => "fit the scene to the view",
            Action::Top | Action::Front | Action::Right | Action::Isometric => "a standard view",
            Action::Rays => "show or hide the traced rays",
            Action::Combinations => {
                "try every combination of filters you choose, ranked by how well they keep the light paths apart"
            }
            Action::Colours => {
                "colour the rays by their wavelength (a band's middle), or by how they ended"
            }
            Action::New => {
                "start a new layout, planar or a table on a breadboard, saved where you choose"
            }
            Action::Undo => "put the file back as it was before the last change",
            Action::Remove => "take the selected item out of the design",
            Action::Add(_) => "add an item to the layout; the arrow has its types",
            Action::TagLens => "make the selected CAD body a lens (glass, n = 1.5 to start)",
            Action::TagMirror => {
                "make the selected CAD body a mirror reflecting on the face you clicked"
            }
            Action::Apply => "write the optimised values into the design's degrees of freedom",
            Action::Move => {
                "move or turn the selected item: drag an arrow along x, y or z, or a ring about it"
            }
            Action::Live => {
                "trace against the design open in SolidCraft, again after each change (read only; SolidCraft's Preferences › Assistant › Let AI agents connect must be on)"
            }
            Action::ApplyLive => {
                "make the optimised values in the design open in SolidCraft: its parts moved (or its bound parameters and joints set), read back, taken back if anything differs"
            }
        }
    }
}

/// A control in a section, promoted to a button or only in the section's menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Item {
    /// What it does.
    pub control: Control,
    /// Shown as a button (else in the section's menu only).
    pub promoted: bool,
}

const fn button(control: Control) -> Item {
    Item {
        control,
        promoted: true,
    }
}

const fn menu(control: Control) -> Item {
    Item {
        control,
        promoted: false,
    }
}

const fn command(id: &'static str) -> Control {
    Control::Command(id)
}

/// A labelled group of controls in a tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Section {
    /// Its label, under the buttons.
    pub name: &'static str,
    /// Its controls, in order.
    pub items: &'static [Item],
}

/// A ribbon tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tab {
    /// Its label.
    pub name: &'static str,
    /// Its sections.
    pub sections: &'static [Section],
}

/// A step of a stepper workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stage {
    /// Its label.
    pub name: &'static str,
    /// What it is for, shown in the inspector.
    pub help: &'static str,
}

/// How a workspace's ribbon is laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// Tabs of sections, as SolidCraft's Design workspace.
    Ribbon(&'static [Tab]),
    /// Numbered stages and a primary command, as SolidCraft's Render workspace.
    Stages {
        /// The stages, in order.
        stages: &'static [Stage],
        /// The primary command, at the right.
        primary: Control,
        /// Tools beside the stages.
        tools: &'static [Item],
    },
}

/// A workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Workspace {
    /// Its id.
    pub id: &'static str,
    /// Its name on the tile.
    pub name: &'static str,
    /// Its accent.
    pub accent: Accent,
    /// Its ribbon.
    pub layout: Layout,
}

const VIEW_SECTION: Section = Section {
    name: "VIEW",
    items: &[
        button(Control::Action(Action::Fit)),
        button(Control::Action(Action::Isometric)),
        menu(Control::Action(Action::Top)),
        menu(Control::Action(Action::Front)),
        menu(Control::Action(Action::Right)),
        button(Control::Action(Action::Rays)),
    ],
};

/// As `VIEW_SECTION`, with the standard views in the menu: the view has them too, and the
/// Layout ribbon its Add controls.
const LAYOUT_VIEW_SECTION: Section = Section {
    name: "VIEW",
    items: &[
        button(Control::Action(Action::Rays)),
        menu(Control::Action(Action::Colours)),
        menu(Control::Action(Action::Fit)),
        menu(Control::Action(Action::Isometric)),
        menu(Control::Action(Action::Top)),
        menu(Control::Action(Action::Front)),
        menu(Control::Action(Action::Right)),
    ],
};

const FILE_SECTION: Section = Section {
    name: "FILE",
    items: &[
        button(Control::Action(Action::Open)),
        button(Control::Action(Action::Reload)),
        button(Control::Action(Action::Undo)),
    ],
};

const LAYOUT_FILE_SECTION: Section = Section {
    name: "FILE",
    items: &[
        button(Control::Action(Action::New)),
        button(Control::Action(Action::Open)),
        button(Control::Action(Action::Undo)),
        menu(Control::Action(Action::Reload)),
    ],
};

const ADD_SECTION: Section = Section {
    name: "ADD",
    items: &[
        button(Control::Action(Action::Add(Category::Lens))),
        button(Control::Action(Action::Add(Category::Filters))),
        button(Control::Action(Action::Add(Category::Source))),
        button(Control::Action(Action::Add(Category::Mirror))),
        button(Control::Action(Action::Add(Category::Detector))),
        button(Control::Action(Action::Add(Category::Microscopy))),
        button(Control::Action(Action::Add(Category::Mechanics))),
        menu(Control::Action(Action::Remove)),
    ],
};

const MODIFY_SECTION: Section = Section {
    name: "MODIFY",
    items: &[button(Control::Action(Action::Move))],
};

const LIBRARY_SECTION: Section = Section {
    name: "LIBRARY",
    items: &[
        button(command("parts")),
        button(command("curves")),
        button(command("materials")),
        menu(command("import-part")),
        menu(command("import-curve")),
        menu(command("import-material")),
    ],
};

/// Every workspace, in the order the switcher lists them.
pub const WORKSPACES: [Workspace; 3] = [
    Workspace {
        id: "cad",
        name: "CAD",
        accent: theme::CAD,
        layout: Layout::Ribbon(&[
            Tab {
                name: "Scene",
                sections: &[
                    FILE_SECTION,
                    Section {
                        name: "TAG",
                        items: &[
                            button(Control::Action(Action::TagLens)),
                            button(Control::Action(Action::TagMirror)),
                            menu(Control::Action(Action::Remove)),
                        ],
                    },
                    Section {
                        name: "INSPECT",
                        items: &[
                            button(command("bodies")),
                            button(command("trace")),
                            button(command("graph")),
                        ],
                    },
                    Section {
                        name: "SOLIDCRAFT",
                        items: &[button(Control::Action(Action::Live))],
                    },
                    VIEW_SECTION,
                ],
            },
            Tab {
                name: "Align",
                sections: &[
                    Section {
                        name: "ALIGN",
                        items: &[
                            button(command("optimize")),
                            button(Control::Action(Action::Apply)),
                            button(Control::Action(Action::ApplyLive)),
                            button(command("check-moves")),
                        ],
                    },
                    Section {
                        name: "SHARE",
                        items: &[button(command("embed"))],
                    },
                ],
            },
            Tab {
                name: "Library",
                sections: &[LIBRARY_SECTION],
            },
        ]),
    },
    Workspace {
        id: "layout",
        name: "Layout",
        accent: theme::LAYOUT,
        layout: Layout::Ribbon(&[
            Tab {
                name: "Layout",
                sections: &[
                    LAYOUT_FILE_SECTION,
                    ADD_SECTION,
                    MODIFY_SECTION,
                    Section {
                        name: "TRACE",
                        items: &[
                            button(command("trace")),
                            button(command("graph")),
                            button(command("separation")),
                            button(command("optimize")),
                            menu(Control::Action(Action::Apply)),
                            menu(command("illumination")),
                            menu(command("leak")),
                            menu(command("fluorescence")),
                            menu(Control::Action(Action::Combinations)),
                        ],
                    },
                    Section {
                        name: "OUTPUT",
                        items: &[button(command("embed")), menu(command("export-placements"))],
                    },
                    LAYOUT_VIEW_SECTION,
                ],
            },
            Tab {
                name: "Library",
                sections: &[LIBRARY_SECTION],
            },
        ]),
    },
    Workspace {
        id: "simulate",
        name: "Simulate",
        accent: theme::SIMULATE,
        layout: Layout::Stages {
            stages: &[
                Stage {
                    name: "Sources",
                    help: "The light: kind, wavelength or spectrum, power and where it starts.",
                },
                Stage {
                    name: "Optics",
                    help: "Lenses, mirrors and filters: glasses, coatings and library parts.",
                },
                Stage {
                    name: "Detectors & merit",
                    help: "Where the light is measured, and what alignment should achieve.",
                },
                Stage {
                    name: "Analyse",
                    help: "Trace, then read the power ledger, the detectors and the clipping.",
                },
            ],
            primary: command("trace"),
            tools: &[
                button(command("graph")),
                button(command("separation")),
                button(command("optimize")),
                button(Control::Action(Action::Apply)),
                button(Control::Action(Action::Undo)),
                button(Control::Action(Action::Rays)),
                button(Control::Action(Action::Fit)),
            ],
        },
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    /// Every command a workspace refers to.
    fn commands() -> Vec<&'static str> {
        let mut out = Vec::new();
        let mut add = |item: &Item| {
            if let Control::Command(id) = item.control {
                if !out.contains(&id) {
                    out.push(id);
                }
            }
        };
        for w in &WORKSPACES {
            match w.layout {
                Layout::Ribbon(tabs) => tabs
                    .iter()
                    .flat_map(|t| t.sections)
                    .flat_map(|s| s.items)
                    .for_each(&mut add),
                Layout::Stages { primary, tools, .. } => {
                    add(&button(primary));
                    tools.iter().for_each(&mut add);
                }
            }
        }
        out
    }

    #[test]
    fn every_command_in_a_workspace_is_in_the_registry() {
        let registry = optobench_commands::Registry::standard();
        for id in commands() {
            let command = registry
                .get(id)
                .unwrap_or_else(|| panic!("`{id}` is not a command"));
            assert!(
                !command.label.is_empty() && !command.icon.is_empty(),
                "{id}"
            );
        }
        assert!(commands().contains(&"trace"));
    }

    #[test]
    fn every_control_and_workspace_has_a_drawn_icon() {
        use crate::icons::ALL;
        let registry = optobench_commands::Registry::standard();
        for command in registry.commands() {
            assert!(
                ALL.contains(&command.icon),
                "command {}: icon {}",
                command.id,
                command.icon
            );
        }
        for w in &WORKSPACES {
            let items: Vec<Item> = match w.layout {
                Layout::Ribbon(tabs) => tabs
                    .iter()
                    .flat_map(|t| t.sections)
                    .flat_map(|s| s.items)
                    .copied()
                    .collect(),
                Layout::Stages { tools, .. } => tools.to_vec(),
            };
            for item in items {
                if let Control::Action(a) = item.control {
                    assert!(ALL.contains(&a.icon()), "{:?}", a);
                }
            }
            assert!(
                ALL.contains(&format!("workspace-{}", w.id).as_str()),
                "{}",
                w.id
            );
        }
    }

    #[test]
    fn workspaces_are_distinct_and_complete() {
        let ids: Vec<&str> = WORKSPACES.iter().map(|w| w.id).collect();
        assert_eq!(ids, ["cad", "layout", "simulate"]);
        let accents: Vec<_> = WORKSPACES.iter().map(|w| w.accent.fill).collect();
        assert!(accents[0] != accents[1] && accents[1] != accents[2] && accents[0] != accents[2]);
        for w in &WORKSPACES {
            if let Layout::Ribbon(tabs) = w.layout {
                assert!(!tabs.is_empty());
                for tab in tabs {
                    assert!(
                        tab.sections
                            .iter()
                            .all(|s| s.items.iter().any(|i| i.promoted)),
                        "{}",
                        tab.name
                    );
                }
            }
        }
    }
}
