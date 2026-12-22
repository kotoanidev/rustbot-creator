//! What part of the graph is in view: panning, zooming and fitting (D-215, D-218–D-220).

use std::time::{Duration, Instant};

use gpui_kit::{Context, Pixels, Point, Window, point, px};
use rustbot_core::{GraphFile, Registry};

use crate::canvas;

use super::Editor;

/// A zoom or fit in progress (D-220): the zoom goes from `zoom.0` to `zoom.1`, while the
/// graph point shown at `on`, a point of the canvas, slides from `at.0` to `at.1`.
pub(super) struct Glide {
    pub(super) start: Instant,
    pub(super) zoom: (f32, f32),
    pub(super) at: ([f32; 2], [f32; 2]),
    pub(super) on: Point<Pixels>,
}

impl Glide {
    /// The zoom and the pan at `progress`, from 0 to 1, eased out.
    pub(super) fn at(&self, progress: f32) -> (f32, Point<Pixels>) {
        let eased = 1. - (1. - progress.clamp(0., 1.)).powi(3);
        let zoom = (self.zoom.0.ln() + (self.zoom.1.ln() - self.zoom.0.ln()) * eased).exp();
        let shown = [
            self.at.0[0] + (self.at.1[0] - self.at.0[0]) * eased,
            self.at.0[1] + (self.at.1[1] - self.at.0[1]) * eased,
        ];
        let pan = self.on - point(px(shown[0] * zoom), px(shown[1] * zoom));
        (zoom, pan)
    }
}

/// How long a zoom or fit takes. Tests see the end at once.
const GLIDE: Duration = if cfg!(test) {
    Duration::ZERO
} else {
    Duration::from_millis(180)
};

/// The grid's step in graph units, which the arrow keys move nodes by (D-220).
pub(super) const GRID: f32 = 20.;

/// The smallest and largest zoom (D-215).
const MIN_ZOOM: f32 = 0.3;
const MAX_ZOOM: f32 = 2.;

/// How much one notch of a mouse wheel zooms (D-218).
pub(super) const WHEEL_ZOOM: f32 = 1.15;

/// How much the zoom buttons and Ctrl+= and Ctrl+− zoom (D-220).
pub(super) const BUTTON_ZOOM: f32 = 1.25;

impl Editor {
    /// A window position in graph coordinates.
    pub(super) fn graph_point(&self, position: Point<Pixels>) -> [f32; 2] {
        let at = position - self.view.get().origin - self.pan;
        [f32::from(at.x) / self.zoom, f32::from(at.y) / self.zoom]
    }

    /// Graph length `value` on screen.
    pub(super) fn scaled(&self, value: f32) -> Pixels {
        px(value * self.zoom)
    }

    /// Zooms by `factor` keeping the graph point under `anchor`, a window position, still.
    pub(super) fn zoom_at(&mut self, factor: f32, anchor: Point<Pixels>) {
        self.glide = None;
        let before = self.graph_point(anchor);
        self.zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        let origin = self.view.get().origin;
        self.pan = anchor - origin - point(self.scaled(before[0]), self.scaled(before[1]));
    }

    /// Zooms smoothly by `factor`, keeping the graph point under `anchor`, a window
    /// position, still. Notches in quick succession build on where the glide is going
    /// (D-220).
    pub(super) fn glide_zoom(&mut self, factor: f32, anchor: Point<Pixels>) {
        let target = self.glide.as_ref().map_or(self.zoom, |glide| glide.zoom.1);
        let at = self.graph_point(anchor);
        self.glide = Some(Glide {
            start: Instant::now(),
            zoom: (self.zoom, (target * factor).clamp(MIN_ZOOM, MAX_ZOOM)),
            at: (at, at),
            on: anchor - self.view.get().origin,
        });
    }

    /// Zooms smoothly by `factor` around the middle of the canvas.
    pub(super) fn zoom_centre(&mut self, factor: f32) {
        let middle = self.view.get().center();
        self.glide_zoom(factor, middle);
    }

    /// Glides to show the whole graph (D-220).
    pub(super) fn glide_fit(&mut self, cx: &Context<'_, Self>) {
        let Some((zoom, centre)) = self.fit_target(cx) else {
            return;
        };
        let view = self.view.get();
        let middle = view.center();
        self.glide = Some(Glide {
            start: Instant::now(),
            zoom: (self.zoom, zoom),
            at: (self.graph_point(middle), centre),
            on: middle - view.origin,
        });
    }

    /// Moves a glide on, asking for the next frame until it ends.
    pub(super) fn step_glide(&mut self, window: &mut Window) {
        let Some(glide) = &self.glide else {
            return;
        };
        let progress = if GLIDE.is_zero() {
            1.
        } else {
            glide.start.elapsed().as_secs_f32() / GLIDE.as_secs_f32()
        };
        (self.zoom, self.pan) = glide.at(progress);
        if progress < 1. {
            window.request_animation_frame();
        } else {
            self.glide = None;
        }
    }

    /// Shows the whole graph: zoomed out as far as it needs, never in past 100%, and
    /// centred (D-215). Nothing happens before the canvas has a size.
    fn fit(&mut self, cx: &Context<'_, Self>) {
        let Some((zoom, [x, y])) = self.fit_target(cx) else {
            return;
        };
        let size = self.view.get().size;
        self.glide = None;
        self.zoom = zoom;
        self.pan = point(
            size.width / 2. - px(x * zoom),
            size.height / 2. - px(y * zoom),
        );
    }

    /// The zoom that shows the whole graph and the graph point to centre: the middle of
    /// the canvas at 100% for an empty graph. `None` before the canvas has a size.
    fn fit_target(&self, cx: &Context<'_, Self>) -> Option<(f32, [f32; 2])> {
        let size = self.view.get().size;
        let (width, height) = (f32::from(size.width), f32::from(size.height));
        if width <= 0. || height <= 0. {
            return None;
        }
        let state = self.state.read(cx);
        let file = state.open_file()?;
        let Some([left, top, right, bottom]) = bounds(file, &state.registry) else {
            return Some((1., [width / 2., height / 2.]));
        };
        let margin = 40.;
        let zoom = ((width - 2. * margin) / (right - left))
            .min((height - 2. * margin) / (bottom - top))
            .clamp(MIN_ZOOM, 1.);
        Some((
            zoom,
            [f32::midpoint(left, right), f32::midpoint(top, bottom)],
        ))
    }

    /// A newly opened graph is shown as laid out if that fits the canvas, and fitted if
    /// not (D-215).
    pub(super) fn fit_new_graph(&mut self, cx: &Context<'_, Self>) {
        let size = self.view.get().size;
        let state = self.state.read(cx);
        let opened = super::opened(state);
        if self.fitted == opened || size.width <= px(0.) {
            return;
        }
        self.fitted = opened;
        let fits = state.open_file().is_some_and(|file| {
            bounds(file, &state.registry).is_none_or(|[_, _, right, bottom]| {
                right <= f32::from(size.width) && bottom <= f32::from(size.height)
            })
        });
        if fits {
            self.pan = Point::default();
            self.zoom = 1.;
        } else {
            self.fit(cx);
        }
    }

    /// The part of the graph on screen, with a margin, as `[left, top, right, bottom]`.
    /// Only what touches it is drawn, so a large graph costs what is visible. `None` until
    /// the canvas has been laid out once.
    pub(super) fn visible(&self) -> Option<[f32; 4]> {
        let size = self.view.get().size;
        if size.width <= px(0.) || size.height <= px(0.) {
            return None;
        }
        let margin = 40.;
        let left = -f32::from(self.pan.x) / self.zoom - margin;
        let top = -f32::from(self.pan.y) / self.zoom - margin;
        Some([
            left,
            top,
            left + f32::from(size.width) / self.zoom + 2. * margin,
            top + f32::from(size.height) / self.zoom + 2. * margin,
        ])
    }
}

/// The graph's extent, `[left, top, right, bottom]` in graph units, or `None` without
/// nodes.
pub(super) fn bounds(file: &GraphFile, registry: &Registry) -> Option<[f32; 4]> {
    file.graph.nodes.iter().fold(None, |extent, (id, node)| {
        let [left, top] = canvas::position(file, id);
        let (pins, lines) = canvas::shape(node, registry);
        let [width, height] = canvas::size(&pins, lines);
        let (right, bottom) = (left + width, top + height);
        Some(
            extent.map_or([left, top, right, bottom], |[l, t, r, b]: [f32; 4]| {
                [l.min(left), t.min(top), r.max(right), b.max(bottom)]
            }),
        )
    })
}

/// `value` on the grid.
pub(super) fn snap(value: f32) -> f32 {
    (value / GRID).round() * GRID
}
