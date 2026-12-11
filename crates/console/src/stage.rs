use eframe::egui::{
    self, Align2, Color32 as C, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};
use std::f32::consts::TAU;

pub const INK: C = C::from_rgb(234, 240, 245);
pub const MUTED: C = C::from_rgb(156, 170, 185);
pub const TEAL: C = C::from_rgb(131, 204, 217);
pub const GOLD: C = C::from_rgb(255, 194, 99);
pub const BASE: C = C::from_rgb(16, 20, 27);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Eyes,
    Orbit,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Material {
    Frost,
    Solid,
}

#[derive(Clone, Copy)]
pub struct Scene<'a> {
    pub on: bool,
    pub mark: Mark,
    pub beat: f32,
    pub phase: &'a str,
    pub caption: &'a str,
    pub material: Material,
    pub scanlines: bool,
}

pub fn show(ui: &mut Ui, scene: Scene<'_>) {
    let width = ui.available_width();
    let height = (width * 0.37).clamp(172.0, 360.0);
    let (area, p) = ui.allocate_painter(vec2(width, height), Sense::hover());
    let r = area.rect;
    let tint = if scene.on {
        TEAL
    } else {
        C::from_rgb(155, 156, 161)
    };
    p.rect_filled(r, 12, C::from_rgb(22, 30, 39));
    p.rect_stroke(
        r,
        12,
        Stroke::new(1.0_f32, C::from_rgb(69, 87, 103)),
        StrokeKind::Inside,
    );
    let c = r.center_top() + vec2(0., r.height() * 0.48);
    let s = (r.height() * 0.16).min(48.0) * (1.0 + scene.beat * 0.055);
    if scene.material == Material::Frost {
        // An opaque matte with an in-app glow. Never reads the desktop or claims compositor blur.
        p.add(egui::Shape::mesh(halo(c, s * 2.0, tint)));
    }
    for f in [1.35, 1.67] {
        p.circle_stroke(c, s * f, Stroke::new(1.0_f32, tint.gamma_multiply(0.26)));
    }
    for k in 0..12 {
        let a = k as f32 * TAU / 12.0;
        let v = vec2(a.cos(), a.sin());
        p.line_segment(
            [c + v * s * 1.6, c + v * s * 1.67],
            Stroke::new(1.0_f32, tint.gamma_multiply(0.46)),
        );
    }
    match scene.mark {
        Mark::Eyes => {
            for (x, y) in [(-0.48, 1.0), (0.48, 0.72)] {
                let center = c + vec2(x * s, 0.);
                let eye = Rect::from_center_size(center, vec2(s * 0.52, s * y));
                p.rect_filled(eye, 40, tint);
                p.rect_filled(
                    Rect::from_center_size(center + vec2(0., -s * 0.14), vec2(s * 0.19, s * 0.17)),
                    20,
                    INK,
                );
            }
        }
        Mark::Orbit => {
            p.circle_stroke(c, s * 0.62, Stroke::new(3.0_f32, tint));
            p.line_segment(
                [c - vec2(s * 0.86, 0.), c + vec2(s * 0.86, 0.)],
                Stroke::new(1.5_f32, tint),
            );
            p.circle_filled(c, 3.0, tint);
        }
    }
    if scene.scanlines {
        // Stage-only raster filter; labels and caption are rendered after this pass.
        let span = Rect::from_center_size(c, vec2(s * 2.7, s * 2.13));
        let mut y = span.top();
        while y < span.bottom() {
            p.line_segment(
                [pos2(span.left(), y), pos2(span.right(), y)],
                Stroke::new(1.0_f32, C::from_black_alpha(58)),
            );
            y += 4.0;
        }
    }
    p.text(
        r.left_top() + vec2(16., 15.),
        Align2::LEFT_TOP,
        if scene.on {
            "STAGE / ON"
        } else {
            "STAGE / OFF"
        },
        FontId::monospace(11.),
        tint,
    );
    p.text(
        r.right_top() + vec2(-16., 15.),
        Align2::RIGHT_TOP,
        scene.phase,
        FontId::proportional(13.),
        INK,
    );
    let y = r.bottom() - 22.;
    let bars = [0.4, 0.7, 0.5, 0.9, 0.6, 0.8, 0.4, 0.6, 0.9, 0.5, 0.65, 0.37];
    for (i, baseline) in bars.into_iter().enumerate() {
        let active = if scene.on {
            baseline * (0.35 + scene.beat * 0.65)
        } else {
            0.13
        };
        let x = r.center().x + (i as f32 - 5.5) * 7.0;
        p.line_segment(
            [pos2(x, y), pos2(x, y - active * 16.)],
            Stroke::new(2.0_f32, tint),
        );
    }
    // Real label outside the paint tree for keyboard zoom and AccessKit.
    ui.add_space(4.0);
    ui.label(egui::RichText::new(scene.caption).size(18.0).color(INK));
}

fn halo(center: Pos2, radius: f32, tint: C) -> egui::Mesh {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(center, tint.gamma_multiply(0.22));
    for k in 0..=48 {
        let a = k as f32 * TAU / 48.0;
        mesh.colored_vertex(center + vec2(a.cos(), a.sin()) * radius, C::TRANSPARENT);
        if k > 0 {
            mesh.add_triangle(0, k, k + 1);
        }
    }
    mesh
}
