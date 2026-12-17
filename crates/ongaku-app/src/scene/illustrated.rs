//! Embedded illustration and motion for the 18 listening rooms.
//! Art coordinates are relative to the original 1600 × 1000 compositions.
//! Keep the frame transform shared by the worker and painter.
use super::*;
use std::cell::RefCell;

fn asset(id: &str, card: bool) -> Option<&'static [u8]> {
    macro_rules! art {
        ($id:literal, $ext:literal) => {
            if card {
                include_bytes!(concat!("../../assets/rooms/", $id, "-card.jpg")) as &[u8]
            } else {
                include_bytes!(concat!("../../assets/rooms/", $id, $ext)) as &[u8]
            }
        };
    }
    Some(match id {
        "studio" => art!("studio", ".svg"),
        "liner" => art!("liner", ".svg"),
        "hifi" => art!("hifi", ".svg"),
        "cassette" => art!("cassette", ".svg"),
        "club" => art!("club", ".svg"),
        "kissa" => art!("kissa", ".svg"),
        "netrunner" => art!("netrunner", ".svg"),
        "synthwave" => art!("synthwave", ".svg"),
        "hearth" => art!("hearth", ".svg"),
        "lofi" => art!("lofi", ".svg"),
        "yatai" => art!("yatai", ".svg"),
        "train" => art!("train", ".svg"),
        "canal" => art!("canal", ".png"),
        "satoyama" => art!("satoyama", ".png"),
        "metro" => art!("metro", ".png"),
        "orbit" => art!("orbit", ".png"),
        "tide" => art!("tide", ".svg"),
        "garden" => art!("garden", ".svg"),
        _ => return None,
    })
}

pub(super) fn pixel(id: &str) -> bool {
    matches!(id, "canal" | "satoyama" | "metro" | "orbit")
}

pub(super) fn known(id: &str) -> bool {
    asset(id, false).is_some()
}

fn frame(r: Rect, deck: bool) -> Rect {
    let size = vec2(1600., 1000.);
    let sz = size * (r.width() / size.x).max(r.height() / size.y);
    Rect::from_min_size(
        r.min + (r.size() - sz) * vec2(if deck { 0.74 } else { 0.64 }, 0.47),
        sz,
    )
}

// The vector scene is rasterized directly at device resolution. Pixel scenes use a
// small original grid with nearest-neighbour sampling. Both are authored in draw/.
enum Plate {
    Lines(usvg::Tree),
    Pixels(tiny_skia::Pixmap),
}
fn parse(id: &str) -> Option<Plate> {
    let bytes = asset(id, false)?;
    if pixel(id) {
        let rgba = image::load_from_memory(bytes).ok()?.into_rgba8();
        let size = tiny_skia::IntSize::from_wh(rgba.width(), rgba.height())?;
        Some(Plate::Pixels(tiny_skia::Pixmap::from_vec(
            rgba.into_raw(),
            size,
        )?))
    } else {
        Some(Plate::Lines(
            usvg::Tree::from_data(bytes, &Default::default()).ok()?,
        ))
    }
}
thread_local! {
    static LAST: RefCell<Option<(&'static str, Plate)>> = const { RefCell::new(None) };
}

pub(super) fn render(s: &Spec) -> Option<(ColorImage, ColorImage)> {
    let id = s.theme.scene;
    LAST.with(|slot| {
        let mut cache = slot.borrow_mut();
        if cache.as_ref().map(|x| x.0) != Some(id) {
            *cache = Some((id, parse(id)?));
        }
        let w = ((s.w as f32 * s.scale).round() as u32).max(1);
        let h = ((s.h as f32 * s.scale).round() as u32).max(1);
        let mut dst = tiny_skia::Pixmap::new(w, h)?;
        let f = frame(
            Rect::from_min_size(Pos2::ZERO, vec2(w as f32, h as f32)),
            s.deck,
        );
        let tf = |x, y| {
            tiny_skia::Transform::from_row(f.width() / x, 0., 0., f.height() / y, f.left(), f.top())
        };
        match &cache.as_ref()?.1 {
            Plate::Lines(tree) => resvg::render(tree, tf(1600., 1000.), &mut dst.as_mut()),
            Plate::Pixels(src) => {
                let paint = tiny_skia::PixmapPaint {
                    quality: tiny_skia::FilterQuality::Nearest,
                    ..Default::default()
                };
                dst.draw_pixmap(0, 0, src.as_ref(), &paint, tf(480., 300.), None);
            }
        }
        // Keep the artwork visible between panels. Tame highlights only in the glass texture.
        let bg = s.theme.p.bg;
        // A custom palette of the opposite lightness needs the picture closer to its own ground.
        let opposite = Theme::by_id(id).is_some_and(|o| o.is_light() != s.theme.is_light());
        let ground = if opposite { 150 } else if id == "studio" { 66 } else { 37 };
        for (c, a) in [(bg, ground), (s.tint, 11)] {
            let mut veil = tiny_skia::Paint::default();
            veil.set_color_rgba8(c.r(), c.g(), c.b(), a);
            dst.fill_rect(
                tiny_skia::Rect::from_xywh(0., 0., w as f32, h as f32)?,
                &veil,
                tiny_skia::Transform::identity(),
                None,
            );
        }
        let mut glass = glass_blur(&dst, s.theme.c.blur * s.scale);
        let light = s.theme.is_light();
        for c in &mut glass.pixels {
            let limit = |v: u8| if light { v.max(128) } else { v.min(127) };
            *c = Color32::from_rgb(limit(c.r()), limit(c.g()), limit(c.b()));
        }
        Some((
            ColorImage::from_rgba_premultiplied([w as usize, h as usize], dst.data()),
            glass,
        ))
    })
}

/// The gallery never decodes the full wallpaper on the UI thread.
pub(crate) fn card(p: &Painter, r: Rect, t: &Theme, hover: f32) {
    if !p.clip_rect().intersects(r) {
        return;
    }
    let key = egui::Id::unique(("scene-card", t.scene));
    let ctx = p.ctx();
    let handle = ctx.data(|d| d.get_temp::<TextureHandle>(key)).or_else(|| {
        let img = image::load_from_memory(asset(t.scene, true)?)
            .ok()?
            .into_rgba8();
        let pic = ColorImage::from_rgba_unmultiplied(
            [img.width() as usize, img.height() as usize],
            img.as_raw(),
        );
        let handle = ctx.load_texture(t.scene, pic, TextureOptions::LINEAR);
        ctx.data_mut(|d| d.insert_temp(key, handle.clone()));
        Some(handle)
    });
    if let Some(tex) = handle {
        let f = frame(r, false);
        let uv = Rect::from_min_max(
            ((r.min - f.min) / f.size()).to_pos2(),
            ((r.max - f.min) / f.size()).to_pos2(),
        );
        p.image(tex.id(), r, uv, Color32::WHITE);
        p.rect_filled(r, 0., alpha(t.p.bg, 0.16 * (1. - hover)));
    }
}

fn wave(x: f32) -> f32 {
    0.5 + 0.5 * x.sin()
}
fn seed(i: usize) -> f32 {
    ((i * 7919 + 421) % 1301) as f32 / 1301.
}

/// Small independent details, painted over the still image. No image deformation or per-frame decode.
pub(super) fn live(p: &Painter, r: Rect, t: &Theme, seconds: f64, deck: bool) {
    let f = frame(r, deck);
    // f32 gets too coarse for smooth motion after a day on screen.
    let seconds = seconds % 7200.;
    let at = |x: f32, y: f32| {
        let pt = if pixel(t.scene) {
            vec2((x * 480.).round() / 480., (y * 300.).round() / 300.)
        } else {
            vec2(x, y)
        };
        f.min + f.size() * pt
    };
    let u = f.width() / 1600.;
    let time = if pixel(t.scene) {
        (seconds * 12.).floor() as f32 / 12.
    } else {
        seconds as f32
    };
    let warm = rgb(0xffbb62);
    let white = Color32::WHITE;
    let glow = |x, y, w, h, c, a| soft_spot(p, at(x, y), vec2(w, h) * u, alpha(c, a));
    let dash = |x, y, w, h, c, a| {
        let pt = at(x, y);
        p.rect_filled(
            Rect::from_center_size(
                pos2(pt.x.round(), pt.y.round()),
                (vec2(w, h) * u).max(Vec2::splat(1.)),
            ),
            0.,
            alpha(c, a),
        );
    };
    let steam = |x: f32, y: f32| {
        for i in 0..12 {
            let k = (time * 0.19 + i as f32 / 12.).fract();
            let dx = 0.012 * (time * 1.5 - k * 6.).sin() * k + k * 0.01;
            glow(
                x + dx,
                y - k * 0.134,
                9. + k * 25.,
                22. + k * 16.,
                white,
                0.095 * (k * std::f32::consts::PI).sin(),
            );
        }
    };
    let ripples = |x: f32, y: f32, w: f32, h: f32, c| {
        for i in 0..38 {
            let k = wave(time * (1.3 + seed(i * 13)) + i as f32 * 2.7);
            dash(
                x + w * seed(i * 17) + 0.005 * k,
                y + h * seed(i * 7),
                (3. + 19. * seed(i * 3)) * k,
                2.,
                c,
                0.58 * k * k,
            );
        }
    };
    match t.scene {
        "studio" => {
            for i in 2..13 {
                let channel = 74. + i as f32 * 154.;
                let (x, y) = (
                    (channel - 0.62 * 740. + 107.) / 1600.,
                    (0.23 * channel + 0.74 * 740. - 247.) / 1000.,
                );
                let color = if i % 4 == 2 { t.p.book } else { t.p.accent };
                glow(
                    x,
                    y,
                    74.,
                    39.,
                    color,
                    0.12 + 0.51 * wave(time * 2.6 - i as f32),
                );
            }
        }
        "hifi" => {
            for i in 0..38 {
                let k = wave(time * 2.1 + i as f32 * 0.72) * wave(time * 3.7 - i as f32 * 0.43);
                let x = (427. + i as f32 * 28.8) / 1600.;
                // Exactly over the drawn segments, so the two never show side by side.
                for j in 0..(1. + 7. * k) as usize {
                    let cell = Rect::from_center_size(at(x, 0.344 - j as f32 * 0.011), vec2(18., 6.) * u);
                    p.rect_filled(cell, u, alpha(t.p.accent, 0.45));
                }
            }
            glow(
                0.26 + 0.69 * wave(time * 0.58),
                0.31,
                100.,
                65.,
                t.p.accent,
                0.15,
            );
        }
        "cassette" => {
            for (x, y) in [(0.504, 0.512), (0.760, 0.448)] {
                let hub = at(x, y);
                p.circle_filled(hub, 52. * u, rgb(0x805025));
                p.circle_filled(hub, 48. * u, rgb(0xaf773e));
                for j in 0..6 {
                    let a = time * 1.55 + j as f32 * std::f32::consts::TAU / 6.;
                    let dir = vec2(a.cos(), a.sin()) * u;
                    p.line_segment(
                        [hub + dir * 37., hub + dir * 52.],
                        Stroke::new(12. * u, rgb(0xffe7bd)),
                    );
                }
                glow(x, y + 0.024, 49., 28., warm, 0.48);
            }
        }
        "club" => {
            for (i, c) in [t.p.accent, t.p.book].into_iter().enumerate() {
                let x = 0.47 + 0.37 * wave(time * 0.54 + i as f32 * 3.);
                let from = at(
                    if i == 0 { 0.83 } else { 0.67 },
                    if i == 0 { 0.17 } else { 0.56 },
                );
                p.add(Shape::convex_polygon(
                    vec![from, at(x - 0.063, 0.86), at(x + 0.063, 0.86)],
                    alpha(c, 0.065),
                    Stroke::NONE,
                ));
                p.line_segment([from, at(x, 0.86)], Stroke::new(u * 1.5, alpha(c, 0.45)));
                glow(x, 0.86, 155., 26., c, 0.25);
            }
        }
        "kissa" => {
            steam(0.442, 0.748);
            let a = time * 3.49;
            glow(
                0.746 + 0.034 * a.cos(),
                0.747 + 0.016 * a.sin(),
                15.,
                4.,
                warm,
                0.62,
            );
        }
        "netrunner" => {
            rain(p, r, &t.p, seconds);
            glow(0.78, 0.33, 255., 245., t.p.accent, 0.15 * wave(time * 1.75));
            ripples(0.23, 0.822, 0.58, 0.115, t.p.book);
        }
        "synthwave" => {
            glow(0.78, 0.39, 330., 250., warm, 0.14 * wave(time * 0.8));
            for i in 0..6 {
                let k = (time * 0.23 + i as f32 / 6.).fract();
                let span = 0.19 + 0.42 * k * k;
                let y = 0.748 + 0.26 * k * k;
                p.line_segment(
                    [at(0.652 - span, y), at(0.652 + span, y)],
                    Stroke::new(
                        (1. + k * 2.) * u,
                        alpha(t.p.accent, 0.36 * (k * std::f32::consts::PI).sin()),
                    ),
                );
            }
        }
        "hearth" => {
            glow(
                0.845,
                0.65,
                269.,
                239.,
                rgb(0xff791f),
                0.14 + 0.13 * wave(time * 4.3) + 0.05 * wave(time * 10.8),
            );
            for i in 0..72 {
                let k = (time * (0.046 + 0.065 * seed(i * 11)) + seed(i * 13)).fract();
                let x = 0.264 + 0.429 * seed(i * 5) + 0.007 * (time + k * 7. + i as f32).sin();
                if (0.36..0.395).contains(&x) || (0.526..0.566).contains(&x) {
                    continue;
                }
                let y = 0.26 - x * 0.19;
                p.circle_filled(
                    at(x, y + (0.49 - y) * k),
                    (1. + 1.6 * seed(i)) * u,
                    alpha(white, 0.7 * (k * std::f32::consts::PI).sin()),
                );
            }
            steam(0.241, 0.741);
        }
        "lofi" => {
            glow(
                0.805,
                0.415,
                158.,
                118.,
                warm,
                0.11 + 0.05 * wave(time * 1.15),
            );
            for i in 0..36 {
                let x = 0.31 + 0.61 * seed(i * 11);
                let k = (time * (0.06 + 0.16 * seed(i * 19)) + seed(i * 7)).fract();
                let y = (0.45 - x * 0.45).max(0.04);
                let a = at(x, y + k * (0.49 - y));
                let v = (k * std::f32::consts::PI).sin();
                p.line_segment(
                    [a, a - vec2(1., 18. + 36. * seed(i)) * u],
                    Stroke::new(u, alpha(white, v * 0.22)),
                );
                p.circle_filled(a, 1.7 * u, alpha(white, v * 0.48));
            }
        }
        "yatai" => {
            let street = p.with_clip_rect(
                Rect::from_min_max(at(0., 0.), at(0.361, 1.)).intersect(p.clip_rect()),
            );
            rain(&street, r, &t.p, seconds);
            glow(0.85, 0.303, 205., 210., warm, 0.15 * wave(time * 1.4));
            steam(0.646, 0.55);
            steam(0.718, 0.55);
        }
        "train" => {
            for (lo, hi) in [(0.071, 0.477), (0.539, 0.942)] {
                let clip = p.with_clip_rect(
                    Rect::from_min_max(at(lo, 0.237), at(hi, 0.618)).intersect(p.clip_rect()),
                );
                for i in 0..8 {
                    let x = 1.3 - 1.6 * (time * (0.17 + 0.10 * seed(i * 9)) + seed(i * 3)).fract();
                    let c = if i % 3 == 0 { t.p.book } else { warm };
                    soft_spot(
                        &clip,
                        at(x, 0.54 + 0.035 * seed(i)),
                        vec2(128., 9.) * u,
                        alpha(c, 0.73),
                    );
                }
            }
        }
        "canal" => {
            ripples(0.17, 0.733, 0.50, 0.18, warm);
            for i in 0..6 {
                let k = (time * 0.037 + seed(i * 13)).fract();
                let x = 0.25 + seed(i * 7) * 0.19 + 0.035 * k;
                let y = 0.35 - 0.29 * k;
                let a = (k * std::f32::consts::PI).sin();
                dash(x, y, 11., 14., rgb(0xff5a36), a);
                dash(x, y + 0.005, 6., 5., warm, a);
                glow(x, y, 25., 25., warm, a * 0.42);
            }
        }
        "satoyama" => {
            ripples(0.04, 0.692, 0.43, 0.157, white);
            let x = (time * 0.031).fract();
            for i in 0..4 {
                let y = 0.18 + i as f32 * 0.024 + 0.02 * (time * 0.45).sin();
                for j in -2i32..=2 {
                    dash(
                        x - i as f32 * 0.031 + j as f32 * 0.002,
                        y + 0.003 * j.abs() as f32 * (time * 5. + i as f32).sin(),
                        4.,
                        3.,
                        t.p.ink,
                        0.8,
                    );
                }
            }
        }
        "metro" => {
            for i in 0..4 {
                let x = (time * 0.088 + seed(i * 3)).fract();
                let y = 0.532 + x * 0.034;
                dash(x, y, 28., 4., t.p.accent, 0.74);
                dash(x + 0.009, y, 5., 6., white, 0.84);
            }
            glow(0.65, 0.06, 20., 20., t.p.book, wave(time * 2.9));
        }
        "orbit" => {
            for i in 0..24 {
                let x = 0.15 + 0.47 * seed(i * 17);
                let y = 0.04 + 0.32 * seed(i * 3);
                let a = wave(time * 1.6 + i as f32 * 23.).powi(5);
                dash(x, y, 3., 11., white, a);
                dash(x, y, 10., 3., white, a);
            }
            let k = (time / 14.).fract();
            if k < 0.09 {
                for i in 0..16 {
                    let v = k * 11. - i as f32 * 0.017;
                    if v > 0. {
                        dash(
                            0.61 - v * 0.40,
                            0.03 + v * 0.29,
                            8.,
                            3.,
                            white,
                            (1. - i as f32 / 16.) * (k * 34.).sin(),
                        );
                    }
                }
            }
        }
        "tide" => ripples(0.08, 0.665, 0.46, 0.13, white),
        "garden" | "liner" => {
            let garden = t.scene == "garden";
            for i in 0..28 {
                let k = (time * (0.034 + seed(i) * 0.04) + seed(i * 13)).fract();
                let x = seed(i * 7) + 0.04 * (k * 5. + i as f32).sin();
                let pt = at(x, k);
                let a = (k * std::f32::consts::PI).sin();
                if garden {
                    let v = vec2((k * 14. + i as f32).cos() * 6., 3.) * u;
                    p.line_segment(
                        [pt - v, pt + v],
                        Stroke::new(5. * u, alpha(rgb(0xef8472), a * 0.76)),
                    );
                } else {
                    p.circle_filled(pt, u * (1.5 + seed(i * 3) * 2.), alpha(white, a * 0.83));
                }
            }
        }
        _ => {}
    }
    if pixel(t.scene) {
        pixel_details(p, f, t.scene, time);
    } else {
        vector_details(p, f, t.scene, time);
    }
}

// Additional motion uses art coordinates so every layer follows the same cover crop.
// Pixel sprites are batched into a single mesh. No per-frame image uploads.
struct Sprites {
    frame: Rect,
    mesh: Mesh,
}
impl Sprites {
    fn point(&self, x: f32, y: f32) -> Pos2 {
        self.frame.min + vec2(x, y) * (self.frame.width() / 480.)
    }
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: Color32) {
        let x = x.round();
        let y = y.round();
        let a = self.point(x, y);
        let b = self.point(x + w, y + h);
        self.mesh.add_colored_rect(Rect::from_min_max(a, b), c);
    }
    // Each character denotes one cell. Equal neighbours share one quad.
    fn stamp(&mut self, x: f32, y: f32, rows: &[&str], colors: &[Color32]) {
        for (j, row) in rows.iter().enumerate() {
            let bytes = row.as_bytes();
            let mut i = 0;
            while i < bytes.len() {
                let key = bytes[i];
                let start = i;
                while i < bytes.len() && bytes[i] == key {
                    i += 1;
                }
                if key != b'.' {
                    self.rect(
                        x + start as f32,
                        y + j as f32,
                        (i - start) as f32,
                        1.,
                        colors[(key - b'0') as usize],
                    );
                }
            }
        }
    }
}

fn pixel_details(p: &Painter, f: Rect, id: &str, time: f32) {
    use std::f32::consts::TAU;
    let mut s = Sprites {
        frame: f,
        mesh: Mesh::default(),
    };
    let amber = rgb(0xffca60);
    let ice = rgb(0xb8faff);
    let dark = rgb(0x131334);
    let pink = rgb(0xff5286);
    let unit = f.width() / 480.;
    match id {
        "satoyama" => {
            // Koinobori on the near pole. Travelling bends lag behind the rigid mouths.
            for j in 0..3 {
                let k = j as f32;
                let y = 36. + k * 20.;
                let (back, belly) = match j {
                    0 => (rgb(0x192c55), rgb(0x5289b2)),
                    1 => (rgb(0xaf2141), rgb(0xff6941)),
                    _ => (rgb(0x09625f), rgb(0x23bda6)),
                };
                let len = 58 - j * 8;
                let lift = 3. * (time * 1.73 + k).sin();
                for a in 0..len {
                    let v = a as f32 / len as f32;
                    let x = 400. - a as f32;
                    let mid = y + lift + v * (3. + 4.5 * (time * 3.5 - v * 7. + k).sin());
                    let body = (6.8 - 0.75 * k) * (1. - 0.69 * v);
                    let r = if v > 0.76 {
                        body + (v - 0.76) * 17.
                    } else {
                        body
                    };
                    let r = r.round();
                    if v <= 0.86 {
                        s.rect(x, mid - r, 1., r * 2. + 1., back);
                    }
                    if v > 0.86 {
                        let split = ((v - 0.86) * 24.).round();
                        // Fork cut from the tail in the direction of the wind.
                        s.rect(x, mid - r, 1., r - split + 1., belly);
                        s.rect(x, mid + split, 1., r - split + 1., belly);
                    } else if a <= 2 {
                        s.rect(x, mid - r, 1., r * 2. + 1., rgb(0xffdb80));
                    } else {
                        s.rect(x, mid, 1., r, belly);
                        if a > 13 && a % 6 < 2 {
                            s.rect(x, mid - 3. + (a % 6) as f32, 1., 2., rgb(0xffefcc));
                            s.rect(x, mid + 1. - (a % 6) as f32, 1., 1., rgb(0xffefcc));
                        }
                    }
                }
                let eye = y + lift - 4.;
                s.stamp(
                    389.,
                    eye,
                    &[".111.", "11011", "10001", "11011", ".111."],
                    &[dark, Color32::WHITE],
                );
                for i in 0..8 {
                    let u = i as f32 / 8.;
                    for sign in [-1., 1.] {
                        s.rect(
                            401. + i as f32,
                            y + lift * (1. - u) + sign * 4. * (1. - u),
                            1.,
                            1.,
                            dark,
                        );
                    }
                }
            }
            s.rect(408., 21., 3., 51., rgb(0x533739));
            s.rect(408., 21., 1., 51., amber);
            s.rect(407., 18., 5., 4., rgb(0xfdbc39));
            // Alternating lamps at the crossing, with a soft changeover.
            for (x, k) in [(382., 0.), (398., std::f32::consts::PI)] {
                let a = wave(time * 4.3 + k);
                soft_spot(
                    p,
                    s.point(x, 155.),
                    Vec2::splat(16. * unit),
                    alpha(rgb(0xff391a), a * 0.79),
                );
                s.rect(x - 2., 153., 5., 5., alpha(rgb(0xffed83), a));
            }
        }
        "canal" => {
            // Koi cruise below the bridge. Staggered tails and widening rings.
            for i in 0..3 {
                let k = i as f32;
                let a = time * (1.8 + 0.2 * k) + k * 2.;
                let x = 36. + ((time * (13. + k * 2.) + 118. * k + 65.) % 390.);
                let y = 251. + k * 14. + (a * 0.46).sin() * 7.;
                let op = ((x - 36.).min(426. - x) / 28.).clamp(0., 1.);
                let c = if i == 1 { rgb(0xffc865) } else { rgb(0xff6535) };
                for j in 0..17 {
                    let v = j as f32 / 16.;
                    let m = y + v * v * 3. * (a * 3.2 - v * 4.).sin();
                    let h = if j > 13 {
                        2.
                    } else if (3..10).contains(&j) {
                        3.
                    } else {
                        1.
                    };
                    let color = if (4..7).contains(&j) || j == 11 {
                        rgb(0xffedd3)
                    } else {
                        c
                    };
                    s.rect(x - j as f32, m - h, 1., h * 2., alpha(color, op * 0.85));
                    if j == 2 {
                        s.rect(x - 2., m - 1., 1., 1., alpha(dark, op));
                    }
                }
                for j in 0..4 {
                    let trail = (time * 0.68 + 0.25 * j as f32).fract();
                    for side in [-1., 1.] {
                        s.rect(
                            x - 7. - trail * 31.,
                            y + side * (3. + trail * 6.),
                            6.,
                            1.,
                            alpha(ice, (1. - trail) * op * 0.75),
                        );
                    }
                }
            }
            for i in 0..9 {
                let k = (time * 0.42 + seed(11 * i)).fract();
                let x = 43. + 360. * seed(5 * i);
                let y = 218. + 61. * seed(7 * i);
                for n in 0..24 {
                    let angle = n as f32 * TAU / 24.;
                    s.rect(
                        x + 16. * k * angle.cos(),
                        y + 5. * k * angle.sin(),
                        2.,
                        1.,
                        alpha(amber, 0.53 * (1. - k)),
                    );
                }
            }
        }
        "metro" => {
            // Commuter cars follow the viaduct grade and disappear behind the tank.
            let nose = (time * 63. + 238.) % 760. - 30.;
            for car in 0..4 {
                let x = nose - 58. * car as f32;
                // A whole car climbs at once, so its windows stay in one row.
                let y = 158. + ((x - 28.) * 0.021).round();
                for j in 0..56 {
                    let xx = x - j as f32;
                    if !(0.0..480.).contains(&xx)
                        || (106.0..197.).contains(&xx)
                        || (38.0..44.).contains(&xx)
                    {
                        continue;
                    }
                    let cut = if car == 0 && j < 5 { 5. - j as f32 } else { 0. };
                    s.rect(xx, y - 10. + cut, 1., 11. - cut, dark);
                    s.rect(xx, y - 10. + cut, 1., 1., rgb(0xa78aff));
                    s.rect(xx, y - 2., 1., 2., pink);
                    if j > 8 && j < 54 && j % 9 < 6 {
                        s.rect(
                            xx,
                            y - 8.,
                            1.,
                            4.,
                            if (j / 9 + car) % 3 == 1 { amber } else { ice },
                        );
                    }
                    if j == 0 && car == 0 {
                        s.rect(xx, y - 4., 2., 2., Color32::WHITE);
                    }
                    if xx > 204. && xx < 385. && j % 4 < 2 {
                        let v = 221. + ((j * 7) % 31) as f32;
                        s.rect(xx, v, 2., 3., alpha(ice, 0.47));
                    }
                }
            }
            // Air traffic with twin navigation lights.
            let x = 429. - (time * 31. + 155.) % 446.;
            let y = 42. + x * 0.073;
            for n in 0..14 {
                s.rect(
                    x + n as f32 * 2.,
                    y + n as f32 * 0.14,
                    2.,
                    1.,
                    alpha(pink, 0.7 - n as f32 * 0.05),
                );
            }
            s.stamp(
                x - 5.,
                y - 3.,
                &["....0..", "..1100.", "2111100", "....0.."],
                &[pink, ice, Color32::WHITE],
            );
        }
        "orbit" => {
            // A small survey craft on an inclined orbit. The station frame occludes the ends.
            let u = (time / 11.4 + 0.15).fract();
            let x = 20. + u * 449.;
            let y = 209. - 161. * u - 34. * (std::f32::consts::PI * u).sin();
            let a = ((x - 68.).min(421. - x) / 23.).clamp(0., 1.);
            let colors = [
                dark,
                rgb(0xd4d7fb),
                ice,
                rgb(0xff9254),
                rgb(0x7474bf),
                Color32::WHITE,
            ]
            .map(|c| alpha(c, a));
            for j in 0..14 {
                let v = j as f32;
                let dy = 0.36 + 0.24 * (std::f32::consts::PI * u).cos();
                s.rect(
                    x - v,
                    y + 8. + dy * v,
                    1.,
                    if j < 7 { 3. } else { 1. },
                    alpha(ice, (1. - v / 14.) * a * wave(time * 10. + v * 0.3)),
                );
            }
            s.stamp(
                x,
                y,
                &[
                    "...............000....",
                    ".............00150....",
                    "..........000155510...",
                    "...00...00111222110...",
                    "...0100011111441000...",
                    "...0411111111000......",
                    "..00441411001.........",
                    ".023044000011.........",
                    ".023400...011.........",
                    "..000.....031.........",
                    ".00........00.........",
                ],
                &colors,
            );
            if a > 0. {
                soft_spot(
                    p,
                    s.point(x, y + 9.),
                    Vec2::splat(13. * unit),
                    alpha(ice, a * (0.28 + 0.27 * wave(time * 9.))),
                );
            }
            for i in 0..9 {
                for j in 0..4 {
                    let k = wave(time * 2.8 + i as f32 * 0.8 + j as f32 * 1.4);
                    s.rect(
                        3. + 49. * i as f32 + 8. * j as f32,
                        283.,
                        6.,
                        2.,
                        alpha(ice, k * k),
                    );
                }
            }
            let pulse = wave(time * 2.4).powi(4);
            soft_spot(
                p,
                s.point(122., 127.),
                Vec2::splat(12. * unit),
                alpha(pink, 0.86 * pulse),
            );
            s.rect(121., 126., 3., 3., alpha(amber, pulse));
        }
        _ => {}
    }
    p.add(Shape::mesh(s.mesh));
}

// Coordinates below are in the same 1600 × 1000 space as draw/vectors.mjs.
fn vector_details(p: &Painter, f: Rect, id: &str, time: f32) {
    use std::f32::consts::{PI, TAU};
    let u = f.width() / 1600.;
    let at = |x: f32, y: f32| f.min + vec2(x, y) * u;
    let line = |a, b, w: f32, c| {
        p.line_segment([a, b], Stroke::new(w * u, c));
    };
    let glow = |x, y, w, h, c, a| soft_spot(p, at(x, y), vec2(w, h) * u, alpha(c, a));
    let poly = |points: Vec<Pos2>, c| {
        p.add(Shape::convex_polygon(points, c, Stroke::NONE));
    };
    let amber = rgb(0xffbb54);
    let white = rgb(0xfff6cb);
    let blue = rgb(0x58eeff);
    let pink = rgb(0xff4784);
    // Soft travelling highlights use a few short segments with tapered ends.
    let arc = |x: f32, y: f32, rx: f32, ry: f32, angle: f32, span: f32, w: f32, color, a: f32| {
        let q = |k: f32| {
            at(
                x + rx * (angle + k * span).cos(),
                y + ry * (angle + k * span).sin(),
            )
        };
        // One strip with soft edges: separate strokes would overlap at every joint.
        let edge = 1. / p.pixels_per_point();
        let half = w * u * 0.5;
        let mut strip = Mesh::default();
        for j in 0..=28u32 {
            let k = j as f32 / 28.;
            let v = angle + k * span;
            let out = vec2(ry * v.cos(), rx * v.sin());
            let out = if out.length() > 0.001 { out.normalized() } else { vec2(0., 1.) };
            let c = alpha(color, a * (k * PI).sin());
            for (d, c) in [(-half - edge, Color32::TRANSPARENT), (-half, c), (half, c), (half + edge, Color32::TRANSPARENT)] {
                strip.colored_vertex(q(k) + out * d, c);
            }
            if j > 0 {
                for i in 0..3 {
                    let b = (j - 1) * 4 + i;
                    strip.add_triangle(b, b + 1, b + 4);
                    strip.add_triangle(b + 1, b + 5, b + 4);
                }
            }
        }
        p.add(Shape::mesh(strip));
    };
    let drops = |start: f32, width: f32, y0: f32, depth: f32, c| {
        for i in 0..14 {
            let k = (time * (0.6 + 0.4 * seed(11 * i)) + seed(13 * i)).fract();
            let x = start + width * seed(5 * i);
            let y = y0 + depth * seed(7 * i);
            let size = (9. + seed(i) * 34.) * k.sqrt();
            for a in [0., PI] {
                arc(x, y, size, size * 0.23, a, PI, 1.9, c, 0.75 * (1. - k));
            }
            if k < 0.26 {
                let v = k / 0.26;
                // One high drop and one low one: an even pair over a ripple looks like a face.
                for (dx, high, r) in [(-7., 46., 1.9), (15., 22., 1.3)] {
                    let dx = if i % 2 == 0 { dx } else { -dx };
                    let pt = at(x + dx * v, y - high * v * (1. - v));
                    p.circle_filled(pt, r * u, alpha(white, 1. - v));
                }
            }
        }
    };
    match id {
        "studio" => {
            // Illuminated VU ladders share the oblique projection of the console.
            let desk = |x: f32, y: f32| at(x - 0.62 * y + 107., x * 0.23 + 0.74 * y - 247.);
            for i in 0..11 {
                let x = i as f32 * 154. + 42.;
                let level = 5.
                    + 12. * wave(time * 2.2 + i as f32 * 0.77)
                    + 4. * wave(time * 5.6 - i as f32);
                for j in 0..22 {
                    let y = 320. - j as f32 * 10.;
                    let c = if j as f32 > level {
                        alpha(rgb(0x111b2d), 0.86)
                    } else if j >= 17 {
                        rgb(0xff7555)
                    } else {
                        rgb(0x70ffca)
                    };
                    line(desk(x, y + 3.), desk(x + 60., y + 3.), 4.2, c);
                }
                let y = 320. - (level + 1.).min(21.).floor() * 10.;
                line(desk(x, y), desk(x + 60., y), 2.8, white);
            }
        }
        "liner" => {
            // The sleeve is rotated twelve degrees. Only the exposed record catches light.
            let theta = -12.0_f32.to_radians();
            let local = |x: f32, y: f32| {
                at(
                    865. + x * theta.cos() - y * theta.sin(),
                    470. + x * theta.sin() + y * theta.cos(),
                )
            };
            for j in 0..23 {
                let a = -0.95 + 1.66 * wave(time * 0.75) + j as f32 * 0.013;
                let point = |r: f32| local(349. + r * a.cos(), 5. + r * a.sin());
                line(
                    point(178.),
                    point(496.),
                    4.5,
                    alpha(rgb(0xe6ecff), 0.115 * (PI * j as f32 / 22.).sin()),
                );
            }
            // Ink pulses travel along the printed staff.
            for j in 0..13 {
                let a = time * 2.4 - j as f32 * 0.52;
                let x = 425. + 18. * j as f32;
                let y = 116. + (j as f32 * 0.7).sin() * 11.;
                let rot = 16.0_f32.to_radians();
                let point = |v: f32| {
                    at(
                        -100. + x * rot.cos() - v * rot.sin(),
                        470. + x * rot.sin() + v * rot.cos(),
                    )
                };
                let tip = point(y - 9. - wave(a) * 40.);
                line(point(y), tip, 2.5, rgb(0x263456));
                p.circle_filled(tip, 3.4 * u, rgb(0xcd4527));
            }
        }
        "hifi" => {
            // Twin phosphor spools and peak holds above the spectrum.
            for x in [198., 294.] {
                let a = time * 1.85 + x * 0.03;
                p.circle_filled(at(x, 284.), 29. * u, rgb(0x0e2329));
                for j in 0..6 {
                    let v = a + j as f32 * TAU / 6.;
                    line(
                        at(x + 9. * v.cos(), 284. + 9. * v.sin()),
                        at(x + 26. * v.cos(), 284. + 26. * v.sin()),
                        4.,
                        rgb(0x63ffdc),
                    );
                }
                p.circle_filled(at(x, 284.), 4. * u, white);
            }
            for i in 0..38 {
                let k = wave(time * 2.1 + i as f32 * 0.72) * wave(time * 3.7 - i as f32 * 0.43);
                let x = 427. + 28.8 * i as f32;
                let y = 344. - (6. + 8. * k.sqrt()).round() * 11.;
                line(
                    at(x - 9., y),
                    at(x + 9., y),
                    6.,
                    if k > 0.62 { amber } else { white },
                );
            }
            let a = 0.95 + 0.64 * wave(0.85 * time);
            arc(1240., 722., 150., 150., a, 0.78, 5., white, 0.84);
        }
        "cassette" => {
            // Moving leader marks and a narrow reflection on the clear inspection window.
            let a = -9.0_f32.to_radians();
            let tape = |x: f32, y: f32| {
                at(
                    1011. + x * a.cos() - y * a.sin(),
                    480. + x * a.sin() + y * a.cos(),
                )
            };
            for y in [14., 32.] {
                line(tape(-92., y), tape(92., y), 15., rgb(0x563021));
                for i in 0..10 {
                    let x = (i as f32 * 18. + time * 69.).rem_euclid(180.) - 90.;
                    line(
                        tape(x, y - 3.),
                        tape(x, y + 3.),
                        3.5,
                        alpha(rgb(0xf7c979), 0.73),
                    );
                }
            }
            let x = 114. - 228. * (time / 4.8).fract();
            let op = (1. - (x / 75.).abs()).clamp(0., 1.);
            for (shift, width) in [(0., 24.), (25., 5.)] {
                line(
                    tape(x + shift + 9., -47.),
                    tape(x + shift - 18., 46.),
                    width,
                    alpha(white, 0.35 * op),
                );
            }
        }
        "club" => {
            for (x, y, c, phase) in [(480., 455., rgb(0xc7ff49), 0.), (1545., 461., pink, PI)] {
                let end = 825. + 331. * (time * 0.76 + phase).sin();
                for j in -3..=3 {
                    let d = (j as f32) * (47. + 27. * wave(time * 1.4 + phase));
                    let q = at(end + d, 806.);
                    line(at(x, y), q, 1.8, alpha(c, 0.45));
                    line(
                        q,
                        at(end + d + (end + d - x) * 0.21, 971.),
                        3.,
                        alpha(c, 0.13),
                    );
                }
                glow(end, 804., 290., 39., c, 0.34);
            }
            for x in [116., 322., 1549.] {
                for y in [495., 681.] {
                    let beat = (time * 1.85).fract();
                    let rad = (30. + 46. * beat) * u;
                    p.circle_stroke(
                        at(x, y),
                        rad,
                        Stroke::new(3. * u, alpha(pink, 0.5 * (1. - beat))),
                    );
                }
            }
        }
        "kissa" => {
            // The platter runs at 33 1/3 rpm, foreshortened like the drawn label.
            let angle = time * TAU * 5. / 9.;
            for j in 0..4 {
                let a = angle + j as f32 * PI / 2.;
                arc(1194., 747., 83., 26., a, 0.71, 5., white, 0.94);
                arc(1194., 747., 201., 62.5, a, 0.49, 3., amber, 0.38);
            }
            for (x, k) in [(481., 0.), (615., 1.3)] {
                let a = -0.16 + 0.62 * (time * 2.1 + k).sin() + 0.12 * (time * 5. + k).sin();
                let pt = at(x, 600.);
                line(
                    pt,
                    at(x + 46. * a.sin(), 600. - 43. * a.cos()),
                    3.5,
                    rgb(0x361323),
                );
                p.circle_filled(pt, 5. * u, rgb(0x5f291c));
            }
            for (x, y) in [(394., 246.), (704., 209.), (1112., 165.)] {
                glow(x, y, 191., 134., amber, 0.1 + 0.15 * wave(time * 1.6 + x));
            }
        }
        "netrunner" => {
            // Counter-rotating segments of the sign and reflected arcs in the street.
            for j in 0..3 {
                let a = j as f32 * TAU / 3.;
                arc(
                    1248.,
                    330.,
                    213.,
                    213.,
                    a - time * 0.62,
                    1.23,
                    6.,
                    pink,
                    0.98,
                );
                arc(
                    1248.,
                    330.,
                    187.,
                    187.,
                    a + time * 0.79,
                    0.85,
                    4.,
                    white,
                    0.94,
                );
                let q = a + time * 0.79 + 0.42;
                glow(
                    1248. + 187. * q.cos(),
                    330. + 187. * q.sin(),
                    55.,
                    55.,
                    pink,
                    0.54,
                );
            }
            drops(145., 1275., 804., 159., blue);
        }
        "synthwave" => {
            // A roadster moves along the vanishing point, leaving two trails.
            let k = (time / 8.5 + 0.22).fract();
            let z = 1. / (1. + k * 6.);
            let x = 1007. - 395. * z + 86. * (k * 5.).sin();
            let y = 686. + 327. * z;
            let a = (1. - k.powi(5)).min(k * 13.);
            let car = |dx: f32, dy: f32| at(x + dx * z, y + dy * z);
            for side in [-1., 1.] {
                poly(
                    vec![
                        car(65. * side, 0.),
                        car(112. * side, 0.),
                        car(180. * side - 132., 280.),
                        car(86. * side - 132., 280.),
                    ],
                    alpha(pink, 0.18 * a),
                );
                line(
                    car(86. * side, 0.),
                    car(130. * side - 132., 280.),
                    3.5 * z,
                    alpha(pink, 0.71 * a),
                );
            }
            poly(
                vec![
                    car(-131., 0.),
                    car(-127., -51.),
                    car(-69., -96.),
                    car(69., -96.),
                    car(127., -51.),
                    car(131., 0.),
                ],
                alpha(rgb(0x110e30), a),
            );
            poly(
                vec![
                    car(-85., -53.),
                    car(-62., -88.),
                    car(62., -88.),
                    car(85., -53.),
                ],
                alpha(rgb(0x9952ad), a),
            );
            for i in 0..4 {
                let x = 63. + 6. * i as f32;
                let y = -85. + 9. * i as f32;
                line(car(-x, y), car(x, y), 3. * z, alpha(rgb(0x271544), a));
            }
            line(car(-123., -48.), car(123., -48.), 4. * z, alpha(blue, a));
            for side in [-1., 1.] {
                line(
                    car(43. * side, -29.),
                    car(114. * side, -29.),
                    11. * z,
                    alpha(pink, a),
                );
                glow(
                    x + 75. * side * z,
                    y - 29. * z,
                    88. * z,
                    39. * z,
                    pink,
                    0.81 * a,
                );
            }
            for j in 0..14 {
                let x = 390. + seed(j * 11) * 616.;
                let y = 52. + seed(j * 5) * 226.;
                let a = wave(time * 1.64 + j as f32 * 5.).powi(6);
                line(at(x - 6., y), at(x + 6., y), 1.4, alpha(white, a));
                line(at(x, y - 9.), at(x, y + 9.), 1.5, alpha(white, a));
            }
        }
        "hearth" => {
            for j in 0..14 {
                let x = 1188. + j as f32 * 25.;
                let k = (time * (0.54 + seed(j) * 0.41) + seed(j * 7)).fract();
                let y = 706. - k * 124.;
                let a = (k * PI).sin();
                let drift = (time * 3.2 + j as f32).sin() * 8.;
                // Tongues with a round foot and soft sides, hottest down the middle.
                let high = 92. + 56. * wave(time * 4. + j as f32);
                for (wide, tall, c, alpha_c) in [(25., 1., rgb(0xff6a0c), 0.62), (13., 0.6, rgb(0xffd45a), 0.55)] {
                    let mut fire = Mesh::default();
                    for n in 0..=14u32 {
                        let k = n as f32 / 14.;
                        let w = wide * (k * 5.).min(1.).sqrt() * (1. - k).powf(0.85);
                        let bend = drift * 1.7 * k * k + 4. * (time * 5. + k * 4. + j as f32).sin() * k;
                        let y = 733. - high * tall * k;
                        fire.colored_vertex(at(x + bend - w, y), Color32::TRANSPARENT);
                        fire.colored_vertex(at(x + bend, y), alpha(c, alpha_c * a * (1. - k * k)));
                        fire.colored_vertex(at(x + bend + w, y), Color32::TRANSPARENT);
                        if n > 0 {
                            let b = (n - 1) * 3;
                            for i in [b, b + 1] {
                                fire.add_triangle(i, i + 1, i + 3);
                                fire.add_triangle(i + 1, i + 4, i + 3);
                            }
                        }
                    }
                    p.add(Shape::mesh(fire));
                }
                line(
                    at(x + drift, y),
                    at(x + drift * 0.8, y + 7.),
                    2.6,
                    alpha(white, a),
                );
            }
            // The iron bars are in front of the moving flames.
            for x in [1226., 1310., 1394., 1478.] {
                line(at(x, 510.), at(x, 742.), 10., rgb(0x3c2120));
            }
            for j in 0..14 {
                let x = j as f32 * 91.;
                let b = (x + 80.) / 1293.;
                let y = 57. + 295. * b * (1. - b) - 17. * x / 1293.;
                let k = wave(time * 1.7 - j as f32 * 0.62).powi(3);
                glow(x, y, 76., 88., amber, k * 0.51);
                p.circle_filled(at(x, y), 7. * u, alpha(white, k));
            }
        }
        "lofi" => {
            // Lift the tip of the sleeping cat's tail and let it settle again.
            let lift = wave(time * 1.4).powi(3);
            // It carries on from the drawn tail, in the same colour. Overlapping discs stay smooth.
            for j in 0..=30 {
                let v = j as f32 / 30.;
                let pt = at(
                    1058. - 56. * v + 7. * lift * v * v,
                    666.8 - (3. + 33. * lift) * v * v + 2.5 * (time * 2.6 - v * 3.).sin() * v,
                );
                p.circle_filled(pt, (12.5 - 4.5 * v) * u, rgb(0x30253b));
            }
            for (j, size) in [(0, 17.), (1, 12.), (2, 6.)] {
                let k = (time * 0.24 + j as f32 * 0.28).fract();
                let x = 931. + k * 41. + 7. * (time * 1.97 + k).sin();
                let y = 554. - k * 105.;
                let a = (k * PI).sin();
                let h = size * 0.65;
                for (a0, b0, a1, b1) in [(-h, -h, h, -h), (h, -h, -h, h), (-h, h, h, h)] {
                    line(
                        at(x + a0, y + b0),
                        at(x + a1, y + b1),
                        2.6,
                        alpha(white, 0.8 * a),
                    );
                }
            }
            // Condensation over the glass, between the vertical mullions.
            for j in 0..24 {
                let x = 371. + seed(j * 5) * 989.;
                if (606.0..656.).contains(&x) || (995.0..1040.).contains(&x) {
                    continue;
                }
                let k = (time * (0.07 + 0.12 * seed(j)) + seed(j * 11)).fract();
                let y = 342. + 173. * k * k;
                let a = (k * PI).sin() * 0.65;
                line(at(x, y - 47. * k), at(x, y), 1.5, alpha(blue, a * 0.56));
                p.circle_filled(at(x, y), 3. * u, alpha(white, a));
            }
        }
        "yatai" => {
            drops(31., 534., 761., 192., pink);
            for (x, y, w) in [(709., 434., 81.), (1360., 303., 123.)] {
                let a = wave(time * 2.1 + x) * 0.3 + 0.06 * wave(time * 5.5 + y);
                glow(x, y, w * 1.8, w * 2., amber, a);
                for i in 0..3 {
                    let k = (time * 0.45 + i as f32 / 3.).fract();
                    arc(
                        x,
                        y,
                        w * 0.91,
                        w * (0.13 + k * 0.8),
                        0.,
                        PI,
                        2.6,
                        rgb(0xffe3a0),
                        0.3 * (k * PI).sin(),
                    );
                }
            }
            for i in 0..7 {
                let k = (time * (0.34 + 0.21 * seed(i)) + seed(7 * i)).fract();
                let x = 441. + i as f32 * 25.;
                let y = 314. + k * k * 409.;
                let a = (k * PI).sin();
                line(at(x, y), at(x, y - 31. * k), 2.3, alpha(white, a * 0.62));
            }
        }
        "train" => {
            // The same oncoming train is visible through both panes. Each pane masks
            // its body, bright carriage windows, moving passenger silhouettes and door seams.
            let nose = 3600. - (time * 840. + 615.).rem_euclid(9350.);
            for (left, right) in [(87., 760.), (873., 1546.)] {
                let pane =
                    Rect::from_min_max(at(left, 307.), at(right, 599.)).intersect(p.clip_rect());
                if !pane.is_positive() {
                    continue;
                }
                let mask = p.with_clip_rect(pane);
                let band = |x: f32, y: f32, w: f32, h: f32, round: f32, c| {
                    mask.rect_filled(Rect::from_min_size(at(x, y), vec2(w, h) * u), round * u, c);
                };
                for car in 0..5 {
                    let x = nose + 651. * car as f32;
                    if x > right || x + 644. < left {
                        continue;
                    }
                    band(x, 337., 644., 294., 20., rgb(0x182d45));
                    band(x + 19., 341., 606., 5., 0., rgb(0x8daabd));
                    band(x + 3., 363., 638., 7., 0., rgb(0xfbb267));
                    band(x, 541., 644., 22., 0., rgb(0xc35a37));
                    band(x, 567., 644., 3., 0., amber);
                    band(x + 251., 377., 133., 235., 3., rgb(0x355066));
                    band(x + 317., 377., 3., 240., 0., rgb(0x122338));
                    for (i, dx) in [19., 136., 262., 329., 399., 515.].into_iter().enumerate() {
                        let door = i == 2 || i == 3;
                        let w = if door { 44. } else { 106. };
                        let c = if (i + car) % 4 == 2 {
                            rgb(0x9cc9d8)
                        } else {
                            rgb(0xffcd80)
                        };
                        band(x + dx, 391., w, 117., 7., c);
                        band(x + dx + 2., 394., w - 4., 9., 3., white);
                        if !door {
                            band(x + dx, 419., w, 5., 0., rgb(0x4e5056));
                            if (i + car) % 3 != 0 {
                                let cx = x + dx + 30. + seed(i + car * 7) * 48.;
                                mask.circle_filled(at(cx, 463.), 14. * u, rgb(0x433343));
                                band(cx - 23., 478., 46., 30., 8., rgb(0x433343));
                            }
                        }
                    }
                }
                for x in [nose + 15., nose + 3228.] {
                    soft_spot(&mask, at(x, 517.), vec2(127., 64.) * u, alpha(amber, 0.77));
                }
                // Nearer supports move across the slower lights in the distance.
                for i in 0..2 {
                    let x = 1600. - (time * 620. + i as f32 * 940.).rem_euclid(1880.);
                    band(x, 293., 17., 324., 0., alpha(rgb(0x111627), 0.78));
                }
            }
        }
        "tide" => {
            // Fan of sea spray follows a ballistic arc away from each breaking crest.
            for (x, y, scale) in [(1362., 277., 1.2), (768., 790., 0.74), (139., 825., 0.64)] {
                for i in 0..32 {
                    let k = (time * (0.32 + 0.39 * seed(i)) + seed(i * 5)).fract();
                    let h = scale * (43. + 123. * seed(17 * i));
                    let dx = scale * (31. + 223. * seed(3 * i));
                    let px = x - dx * k;
                    let py = y - 4. * h * k * (1. - k) + 94. * k;
                    let a = (k * PI).sin();
                    p.circle_filled(
                        at(px, py),
                        scale * u * (1.8 + 3.3 * seed(i * 7)),
                        alpha(white, 0.98 * a),
                    );
                }
            }
            for j in 0..4 {
                let k = (time / 29. + j as f32 * 0.045 + 0.16).fract();
                let x = -130. + 1810. * k;
                let y = 206. + 47. * (k * TAU + 1.).sin() + j as f32 * 19.;
                let a = time * 3.4 + j as f32;
                let span = 17. + j as f32 * 5.;
                for side in [-1., 1.] {
                    let wing = at(x + side * span * 0.49, y - 9. - 4. * a.sin());
                    line(at(x, y), wing, 4., rgb(0x16394c));
                    line(
                        wing,
                        at(x + side * span, y - 5. - 15. * a.sin()),
                        2.2,
                        rgb(0x16394c),
                    );
                }
            }
        }
        "garden" => {
            // Separate left and right wing shapes fold about each thorax.
            for j in 0..4 {
                let b = j as f32;
                let x = 368.
                    + 246. * b
                    + 115. * (time * 0.81 + b * 1.92).sin()
                    + 32. * (time * 1.8).cos();
                let y =
                    402. + 134. * (time * 0.74 + 2.81 * b).sin() + 33. * (time * 1.75 + b).cos();
                let size = 0.72 + 0.21 * wave(time * 0.72 + b);
                let r = 0.45 * (time * 1.2 + b).sin();
                let q = |a: f32, b: f32| {
                    at(
                        x + size * (a * r.cos() - b * r.sin()),
                        y + size * (a * r.sin() + b * r.cos()),
                    )
                };
                let color = if j % 2 == 0 {
                    rgb(0xff8056)
                } else {
                    rgb(0x3aa7a2)
                };
                let wing = 0.17 + 0.83 * wave(time * 12. + b * 2.6);
                for side in [-1., 1.] {
                    let w = side * wing;
                    for (ratio, c) in [(1., rgb(0x273d43)), (0.81, color)] {
                        let v = w * ratio;
                        poly(
                            vec![
                                q(0., -4.),
                                q(26. * v, -22. * ratio),
                                q(33. * v, -19. * ratio),
                                q(24. * v, -2.),
                                q(0., 4.),
                            ],
                            c,
                        );
                        poly(
                            vec![
                                q(0., 1.),
                                q(23. * v, -3.),
                                q(17. * v, 12. * ratio),
                                q(8. * v, 17. * ratio),
                                q(0., 7.),
                            ],
                            c,
                        );
                    }
                    p.circle_filled(q(22. * w, -11.), 2.8 * u, white);
                    line(q(0., -5.), q(6. * side, -14.), 1.2, rgb(0x223238));
                }
                line(q(0., -6.), q(0., 11.), 3.6, rgb(0x192e36));
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secondary_layers_have_motion_and_repeatable_timing() {
        let ctx = egui::Context::default();
        let r = Rect::from_min_size(Pos2::ZERO, vec2(960., 600.));
        for t in Theme::all() {
            let snapshot = |time: f32| {
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(r),
                        ..Default::default()
                    },
                    |ui| {
                        if pixel(t.id) {
                            pixel_details(ui.painter(), r, t.id, time);
                        } else {
                            vector_details(ui.painter(), r, t.id, time);
                        }
                    },
                );
                out.textures_delta.clear();
                let mut sig = Vec::new();
                for item in ctx.tessellate(out.shapes, out.pixels_per_point) {
                    if let egui::epaint::Primitive::Mesh(m) = item.primitive {
                        for v in m.vertices {
                            assert!(v.pos.is_finite());
                            sig.push((v.pos, v.color));
                        }
                    }
                }
                sig
            };
            let a = snapshot(3.0);
            let b = snapshot(4.5);
            assert!(!a.is_empty() && !b.is_empty(), "{}", t.id);
            assert!(a != b, "{} secondary layer is static", t.id);
            assert!(a == snapshot(3.0), "{} depends on frame history", t.id);
        }
    }

    #[test]
    fn room_art_motion_and_glass() {
        let ctx = egui::Context::default();
        for t in Theme::all() {
            match parse(t.id).unwrap() {
                Plate::Lines(tree) => {
                    assert_eq!([tree.size().width(), tree.size().height()], [1600., 1000.])
                }
                Plate::Pixels(pm) => assert_eq!([pm.width(), pm.height()], [480, 300]),
            }
            assert_eq!(
                image::load_from_memory(asset(t.id, true).unwrap())
                    .unwrap()
                    .width(),
                448
            );
            assert!(has_live(&t));
            for (w, h, scale, deck) in [
                (640, 420, 1.0, false),
                (540, 640, 1.25, true),
                (900, 360, 1.5, true),
            ] {
                let s = Spec {
                    theme: t,
                    w,
                    h,
                    scale,
                    tint: t.p.accent,
                    deck,
                };
                let (sharp, blur) = render(&s).unwrap();
                assert_eq!(
                    sharp.size,
                    [(w as f32 * scale) as usize, (h as f32 * scale) as usize]
                );
                assert!(sharp.pixels.iter().all(|c| c.a() == 255));
                let light = t.is_light();
                assert!(
                    blur.pixels
                        .iter()
                        .all(|c| [c.r(), c.g(), c.b()].iter().all(|v| (*v >= 128) == light))
                );
                let rect = Rect::from_min_size(Pos2::ZERO, vec2(w as f32, h as f32));
                let motion = |sec, active| {
                    let mut out = ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(rect),
                            ..Default::default()
                        },
                        |ui| {
                            paint_live(ui.painter(), rect, &t, sec, active, deck);
                        },
                    );
                    out.textures_delta.clear();
                    let shapes = ctx.tessellate(out.shapes, out.pixels_per_point);
                    let mut sig = Vec::new();
                    for item in shapes {
                        if let egui::epaint::Primitive::Mesh(m) = item.primitive {
                            for v in m.vertices {
                                assert!(v.pos.is_finite());
                                sig.push((v.pos, v.color));
                            }
                        }
                    }
                    sig
                };
                let a = motion(0.51, true);
                assert!(!a.is_empty(), "{}", t.id);
                assert_ne!(a, motion(1.73, true), "{} has no motion", t.id);
                assert!(motion(1.73, false).is_empty());
            }
        }
    }
}
