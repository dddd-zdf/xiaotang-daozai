//! Detached taskbar controls. Reservations belong to this frame. Navigation
//! uses what actually fit while collapsed, including while the panel is open.
use super::{egui, App, Cmd, Env, Pos2, Rect, Vec2, BAR_H, MUSIC_PAGE};
#[cfg(feature = "sdk-js")]
use super::{Card, Layout, PAGE_NAMES};
use crate::taskbar_lane::Lane;

const MUSIC_WIDTH: f32 = 76.0;
const GAP: f32 = 12.0;
const PADDING: f32 = GAP + 4.0;

#[derive(Clone, Copy)]
struct Action {
    index: usize,
    width: f32,
}

#[derive(Default)]
struct Footprint {
    music: Option<f32>,
    quick: Option<f32>,
}

#[derive(Default)]
pub(super) struct TaskbarControls {
    music: bool,
    quick: Option<Action>,
    shown: Footprint,
}

#[derive(Default, Clone, Copy)]
pub(crate) struct Rects {
    pub(crate) music: Option<Rect>,
    pub(crate) quick: Option<Rect>,
}

impl Rects {
    pub(super) fn contains(self, point: Pos2) -> bool {
        self.music.is_some_and(|r| r.contains(point)) || self.quick.is_some_and(|r| r.contains(point))
    }
}

impl TaskbarControls {
    pub(super) fn reserved(&self) -> f32 {
        let music = if self.music { MUSIC_WIDTH + PADDING } else { 0.0 };
        music + self.quick.map_or(0.0, |action| action.width + PADDING)
    }

    fn place(&self, lane: Lane, win: Rect, occupied: Rect) -> Rects {
        let left = win.center().x + lane.left;
        let adjacent = |body: Rect, width: f32| {
            let x = if lane.anchor_right {
                body.left() - GAP - width / 2.0
            } else {
                body.right() + GAP + width / 2.0
            };
            let center = Pos2::new(x, win.bottom() - lane.height / 2.0);
            let rect = Rect::from_center_size(center, Vec2::new(width, BAR_H.min(lane.height)));
            (rect.left() >= left && rect.right() <= left + lane.width && win.contains_rect(rect)).then_some(rect)
        };
        let music = if self.music {
            adjacent(occupied, MUSIC_WIDTH)
        } else {
            None
        };
        let quick = self
            .quick
            .and_then(|q| adjacent(music.map_or(occupied, |r| occupied.union(r)), q.width));
        Rects { music, quick }
    }
}

impl App {
    pub(crate) fn taskbar_replaces_page(&self, page: usize) -> bool {
        let Some(lane) = self.taskbar_lane else {
            return false;
        };
        if !self.settings.in_taskbar() || !self.settings.fork.taskbar_controls_only {
            return false;
        }
        if page == MUSIC_PAGE {
            return self.settings.fork.taskbar_music_capsule
                && self
                    .taskbar_controls
                    .shown
                    .music
                    .is_some_and(|width| width <= lane.width)
                && self
                    .settings
                    .visible_pages
                    .iter()
                    .enumerate()
                    .any(|(i, &on)| i != MUSIC_PAGE && on);
        }
        #[cfg(feature = "sdk-js")]
        if self
            .taskbar_controls
            .shown
            .quick
            .is_some_and(|width| width <= lane.width)
        {
            return page
                .checked_sub(PAGE_NAMES.len())
                .and_then(|i| self.status_pages.get(i))
                .is_some_and(|(id, _)| id == &self.settings.fork.taskbar_quick_action);
        }
        false
    }

    /// Keep inline widgets in their original order. The detached action is
    /// last so existing slot-to-display indices remain valid.
    #[cfg(feature = "sdk-js")]
    pub(super) fn plan_taskbar_controls(
        &mut self,
        displays: &mut [crate::sdk_spike::local::PinnedDisplay],
        layout: &mut Layout,
        env: &Env,
        suppress: bool,
    ) -> usize {
        self.taskbar_controls.quick = None;
        self.taskbar_controls.music = false;
        let Some(lane) = self
            .taskbar_lane
            .filter(|_| !self.open && !suppress && !self.side() && !env.fullscreen_hidden && !env.screen_locked)
        else {
            return displays.len();
        };

        let mut inline = displays.len();
        if !self.settings.fork.taskbar_quick_action.is_empty() {
            if let Some(i) = displays.iter().position(|display| {
                display.plugin == self.settings.fork.taskbar_quick_action
                    && display.is_primary_action()
                    && lane.width >= layout.width + display.width(156.0).max(24.0) + 32.0
            }) {
                inline -= 1;
                displays[i..].rotate_left(1);
                self.taskbar_controls.quick = Some(Action {
                    index: inline,
                    width: displays[inline].width(156.0).max(24.0),
                });
            }
        }
        if self.settings.fork.taskbar_music_capsule
            && self.module_on(MUSIC_PAGE)
            && self.media.is_music()
            && !self.island_lyrics_active()
            && !self.effective_minimal()
            && self.notice.is_none()
        {
            let pins: f32 = displays[..inline].iter().map(|d| d.width(156.0).min(58.0) + GAP).sum();
            let needed = layout.width + pins + self.unread_stack_len(true) + self.taskbar_controls.reserved();
            if lane.width >= needed + MUSIC_WIDTH + PADDING + GAP {
                self.taskbar_controls.music = true;
                layout.hide_music();
            }
        }
        inline
    }

    pub(crate) fn taskbar_rects(&self, win: Rect, occupied: Rect) -> Rects {
        if self.open || self.notice.is_some() || self.taskbar_lift.pos > 0.1 {
            return Rects::default();
        }
        self.taskbar_lane
            .map_or_else(Rects::default, |lane| self.taskbar_controls.place(lane, win, occupied))
    }

    pub(super) fn draw_taskbar_controls(
        &mut self,
        ui: &egui::Ui,
        painter: &egui::Painter,
        win: Rect,
        occupied: Rect,
        env: &Env,
        glass_skin: bool,
        cmds: &mut Vec<Cmd>,
    ) -> Rects {
        let rects = if env.fullscreen_hidden || env.screen_locked {
            Rects::default()
        } else {
            self.taskbar_rects(win, occupied)
        };
        if !self.open {
            self.taskbar_controls.shown = Footprint {
                music: rects.music.map(|r| occupied.union(r).width()),
                quick: rects.quick.map(|r| occupied.union(r).width()),
            };
            if self.taskbar_replaces_page(self.page) {
                let first = self.navigation_pages().next();
                if let Some(page) = first {
                    self.go(page, 1.0);
                }
            }
        }
        #[cfg(feature = "sdk-js")]
        {
            if let Some(rect) = rects.music {
                use crate::music_bar::QuickControls;
                let radius = rect.height() / 2.0;
                painter.rect_filled(rect, radius, self.island_overlay_fill());
                if glass_skin {
                    painter.rect_stroke(
                        rect,
                        radius,
                        egui::Stroke::new(1.0_f32, self.glass_rim()),
                        egui::StrokeKind::Inside,
                    );
                }
                let card = Card::new(ui, Pos2::ZERO, rect.intersect(win));
                let playing_t =
                    ui.ctx()
                        .animate_bool_with_time(egui::Id::new("taskbar-music-playing"), self.media.playing, 0.16);
                let glassy = self.glassy();
                let glass_gpu = card.live && self.glass_controls_ready();
                let (action, _) = crate::music_bar::draw_quick_controls(
                    &card,
                    rect.center().x - 28.0,
                    rect.center().y,
                    QuickControls::PrevPlayNext,
                    self.media.playing,
                    playing_t,
                    glassy,
                    glass_gpu,
                    false,
                    |resp, pressed| self.glass_control_scale(resp, pressed),
                );
                if let Some(action) = action {
                    cmds.push(self.music_bar_command(action));
                }
            }
            if let Some((rect, index)) = rects.quick.zip(self.taskbar_controls.quick.map(|q| q.index)) {
                let card = Card::new(ui, Pos2::ZERO, rect.intersect(win));
                let theme = self.pinned_canvas_theme();
                let display = &self.pinned_displays[index];
                let (click, repaint, animating) =
                    display.draw_detached(&card, rect.center().x, rect.center().y, rect.width(), theme);
                self.visible_plugin_pins.push(index);
                self.pinned_frame.include(repaint, animating);
                if let Some(primary) = click {
                    let id = display.plugin.clone();
                    self.click_pinned(ui.ctx(), &id, primary);
                }
            }
        }
        #[cfg(not(feature = "sdk-js"))]
        let _ = (ui, painter, glass_skin, cmds);
        rects
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn geometry_respects_both_anchors_and_keeps_gaps_out_of_hit_testing() {
        let win = Rect::from_min_size(Pos2::ZERO, Vec2::new(500.0, 50.0));
        let occupied = Rect::from_min_max(Pos2::new(180.0, 10.0), Pos2::new(320.0, 40.0));
        let controls = TaskbarControls {
            music: true,
            quick: Some(Action { index: 0, width: 28.0 }),
            ..Default::default()
        };
        for anchor_right in [true, false] {
            let lane = Lane {
                height: 48.0,
                left: -250.0,
                width: 500.0,
                anchor_right,
                center: 250,
            };
            let rects = controls.place(lane, win, occupied);
            let (music, quick) = (rects.music.unwrap(), rects.quick.unwrap());
            assert_eq!(music.union(quick).width(), MUSIC_WIDTH + GAP + quick.width());
            assert_eq!(quick.left() < music.left(), anchor_right);
            assert!(rects.contains(music.center()) && rects.contains(quick.center()));
            let gap = if anchor_right { quick.right() } else { music.right() };
            assert!(!rects.contains(Pos2::new(gap + GAP / 2.0, music.center().y)));
            let narrow = controls.place(
                Lane {
                    left: -165.0,
                    width: 330.0,
                    ..lane
                },
                win,
                occupied,
            );
            assert!(narrow.music.is_some() && narrow.quick.is_none());
        }
    }
}
