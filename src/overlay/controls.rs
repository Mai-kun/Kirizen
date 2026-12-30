//! Capture geometry and completion are independent. In particular a button
//! press owns its whole gesture, even if it ends outside the toolbar.
use super::*;
use Button::*;

pub(super) type Pixel = (u32, u32);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Drag {
    Control(Option<Button>),
    Scene(Pixel),
}

pub(super) struct Controls {
    pub mode: Button,
    pub output: Action,
    pub auto_save: bool,
    pub recording: bool,
    pub ready: bool,
    loaded: bool,
    limits: [u32; 2],
    pub options: panel::RecordingOptions,
    screenshot_mode: Button,
    pub zoom: bool,
    pub adjust: bool,
    pub hidden: bool,
    pub menu: bool,
    pub hover: Option<Button>,
    pub focus: Option<Button>,
    pub drag: Option<Drag>,
}

impl Controls {
    pub fn new(output: Action) -> Self {
        Self {
            mode: Region,
            output,
            auto_save: false,
            recording: false,
            ready: false,
            loaded: false,
            limits: [2160, 480],
            options: Default::default(),
            screenshot_mode: Region,
            zoom: false,
            adjust: false,
            hidden: false,
            menu: false,
            hover: None,
            focus: None,
            drag: None,
        }
    }

    pub fn configured(settings: &Settings) -> Self {
        use kirizen::config::CaptureMode;
        let mut c = Self::new(settings.capture_action());
        c.mode = match settings.mode {
            CaptureMode::Region => Region,
            CaptureMode::Window => Window,
            CaptureMode::Monitor => Monitor,
            CaptureMode::All => All,
            CaptureMode::Lasso => Lasso,
        };
        c.auto_save = settings.capture_auto_save();
        c
    }

    pub fn switch(&mut self, recording: bool, primary: Action) {
        if recording {
            if !self.loaded {
                // Keep recorder preferences off the screenshot startup path.
                if let Ok(store) = crate::recorder_preferences::Store::load() {
                    let defaults = store.preferences();
                    self.options.gif = defaults.format == 1;
                    self.options.autosave = defaults.effective_save();
                    self.limits = [
                        [720, 1080, 2160][defaults.mp4[1]],
                        [360, 480, 720][defaults.gif[1]],
                    ];
                    self.options.playback = !defaults.system.is_empty();
                    // A stored input device is never microphone consent.
                }
                self.loaded = true;
            }
            self.screenshot_mode = self.mode;
            self.mode = Region;
        } else {
            self.mode = self.screenshot_mode;
        }
        self.output = primary;
        self.recording = recording;
        self.ready = false;
        self.adjust = false;
        self.zoom = false;
    }

    pub fn valid_area(&self, rect: Rect) -> bool {
        let gif = self.options.gif;
        kirizen::record_geometry::size(
            rect.bounds().map(|n| n as i32),
            self.limits[usize::from(gif)],
            gif,
        )
        .is_some()
    }

    pub fn state(&self, hints: bool) -> panel::State {
        panel::State {
            mode: self.mode,
            action: output_button(self.output),
            auto_save: self.auto_save,
            ready: self.ready,
            recording: self.recording.then_some(self.options),
            zoom: self.zoom,
            adjust: self.adjust,
            menu: self.menu,
            hover: self.hover,
            pressed: match self.drag {
                Some(Drag::Control(button)) if self.hover == button => button,
                _ => None,
            },
            focus: self.focus,
            tip: self.drag.is_none() && (self.focus.is_some() || hints && self.hover.is_some()),
        }
    }

    pub fn step(&mut self, reverse: bool) {
        self.hidden = false;
        self.hover = None;
        let items: &[Button] = if self.menu {
            &panel::TOOLS
        } else if self.ready {
            &panel::READY
        } else if self.recording {
            &panel::RECORD
        } else {
            &panel::MAIN
        };
        let n = items.len();
        let pos = items.iter().position(|&b| self.focus == Some(b));
        let mut index = if reverse {
            (pos.unwrap_or(0) + n - 1) % n
        } else {
            pos.map_or(0, |i| (i + 1) % n)
        };
        while !self.state(false).enabled(items[index]) {
            index = (index + if reverse { n - 1 } else { 1 }) % n;
        }
        self.focus = Some(items[index]);
    }

    pub fn begin(&mut self, point: Pixel, inside: bool, hit: Option<Button>) {
        self.focus = None;
        self.hover = hit;
        self.drag = Some(if self.menu || inside {
            Drag::Control(hit)
        } else {
            Drag::Scene(point)
        });
    }

    pub fn release_control(
        &mut self,
        start: Option<Button>,
        end: Option<Button>,
    ) -> Option<Button> {
        self.hover = end;
        if start.is_none() {
            self.menu = false;
        }
        start.filter(|&b| Some(b) == end)
    }

    pub fn set_mode(&mut self, mode: Button, fallback: Action) {
        if self.output == Action::Sample || self.output == Action::Scroll && mode != Region {
            self.output = fallback;
        }
        self.mode = mode;
        if mode == Lasso {
            self.zoom = false;
        }
    }

    pub fn choose(&mut self, action: Action) {
        if matches!(action, Action::Scroll | Action::Sample) {
            self.mode = Region;
        }
        self.output = action;
    }
}

pub(super) fn valid_drag(from: Pixel, to: Pixel) -> bool {
    from.0 != to.0 && from.1 != to.1
}

pub(super) fn shortcut(key: u16) -> Option<Button> {
    Some(match key {
        VK_D => Region,
        VK_W => Window,
        VK_M => Monitor,
        VK_A => All,
        VK_F => Lasso,
        VK_T => More,
        VK_R => Recall,
        VK_Z => Zoom,
        VK_SPACE => Adjust,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_must_span_both_axes_in_either_direction() {
        for p in [(4, 4), (4, 12), (1, 4)] {
            assert!(!valid_drag((4, 4), p));
        }
        assert!(valid_drag((4, 4), (3, 5)));
        assert!(valid_drag((1919, 900), (2110, 100)));
    }

    #[test]
    fn toolbar_owns_mismatched_drags_and_menu_dismissal() {
        let mut c = Controls::new(Action::Copy);
        c.begin((10, 20), true, Some(Edit));
        assert_eq!(c.drag.take(), Some(Drag::Control(Some(Edit))));
        assert_eq!(c.release_control(Some(Edit), Some(Save)), None);
        assert_eq!(c.release_control(Some(Edit), None), None);
        assert_eq!(c.release_control(Some(Edit), Some(Edit)), Some(Edit));
        c.menu = true;
        c.begin((10, 20), false, None);
        assert_eq!(c.drag.take(), Some(Drag::Control(None)));
        assert_eq!(c.release_control(None, None), None);
        assert!(!c.menu);
        c.begin((10, 20), false, None);
        assert_eq!(c.drag, Some(Drag::Scene((10, 20))));
    }

    #[test]
    fn actions_survive_mode_changes_and_navigation_never_publishes() {
        for action in [Action::Copy, Action::Edit] {
            let mut c = Controls::new(Action::Copy);
            c.choose(action);
            for mode in [Lasso, All, Monitor, Window, Region] {
                c.set_mode(mode, Action::Copy);
                assert_eq!(c.output, action);
            }
            c.step(false);
            assert_eq!(c.focus, Some(Screenshot));
            c.step(true);
            assert_eq!(c.focus, Some(Close));
            c.menu = true;
            c.step(false);
            assert_eq!(c.focus, Some(Ocr));
            c.step(true);
            assert_eq!(c.focus, Some(Adjust));
            assert_eq!(c.output, action);
            assert!(c.state(false).tip);
        }
    }
}
