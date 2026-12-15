use studio_core::model::Format;
use studio_core::voice::demo;
use studio_render::{raster, rig, scene::Composition};

fn demo_comp(format: Format) -> Composition {
    Composition::estimate(demo::storyboard(), format)
}

/// Mean absolute RGB difference inside a rectangle.
fn diff(a: &[u8], b: &[u8], w: u32, (x0, y0, x1, y1): (u32, u32, u32, u32)) -> f64 {
    let mut sum = 0u64;
    let mut n = 0u64;
    for y in y0..y1 {
        for x in x0..x1 {
            let i = ((y * w + x) * 4) as usize;
            sum += (0..3)
                .map(|c| (a[i + c] as i32 - b[i + c] as i32).unsigned_abs() as u64)
                .sum::<u64>();
            n += 3;
        }
    }
    sum as f64 / n as f64
}

#[test]
fn frames_have_the_format_size_and_the_logo_watermark() {
    for format in [Format::Vertical, Format::Horizontal] {
        let mut comp = demo_comp(format);
        let (w, h) = format.size();
        let d = comp.duration();
        for t in [0.0, d / 2.0, d - 0.05] {
            let with = raster::render(&comp.frame_svg(t), w, h).unwrap();
            assert_eq!(with.len(), (w * h * 4) as usize);
            comp.watermark = false;
            let without = raster::render(&comp.frame_svg(t), w, h).unwrap();
            comp.watermark = true;
            let lw = if format == Format::Vertical {
                0.7
            } else {
                0.38
            } * w as f64;
            let cy = 0.42 * h as f64;
            let zone = (
                ((w as f64 - lw) / 2.0) as u32,
                (cy - lw / 2.0) as u32,
                ((w as f64 + lw) / 2.0) as u32,
                (cy + lw / 2.0) as u32,
            );
            assert!(
                diff(&with, &without, w, zone) > 1.0,
                "{format:?} t={t}: logo absent"
            );
        }
    }
}

#[test]
fn uniform_text_is_actually_drawn() {
    // Same character with and without the "Tobin IA" text: the font must be found and rendered.
    let (angles, body_dy, lift, legs) =
        rig::pose_state(studio_core::model::Pose::Idle, None, 0.0, false);
    let st = rig::CharState {
        angles,
        expression: studio_core::model::Expression::Neutral,
        mouth: None,
        blink: false,
        body_dy,
        lift,
        legs,
        flip: false,
    };
    let wrap = |body: String| {
        format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="700">{body}</svg>"#)
    };
    let svg = rig::character_svg(&st, &rig::Marks::default());
    let a = raster::render(&wrap(svg.clone()), 400, 700).unwrap();
    let b = raster::render(&wrap(svg.replace(">Tobin IA</text>", "></text>")), 400, 700).unwrap();
    assert!(diff(&a, &b, 400, (110, 330, 290, 380)) > 5.0);
}

#[test]
fn rendering_is_deterministic() {
    let comp = demo_comp(Format::Vertical);
    let a = raster::render(&comp.frame_svg(3.3), 540, 960).unwrap();
    let b = raster::render(&comp.frame_svg(3.3), 540, 960).unwrap();
    assert!(a == b);
}

#[test]
fn every_scene_kind_renders() {
    // All backgrounds, props, poses, animations and transitions go through resvg without error.
    use studio_core::model::*;
    let mut sb: Storyboard = demo::storyboard();
    let base = sb.scenes[0].clone();
    sb.scenes.clear();
    let n = Preset::ALL
        .len()
        .max(PropType::ALL.len().div_ceil(2))
        .max(Pose::ALL.len());
    for i in 0..n {
        let mut s = base.clone();
        s.id = format!("s{:02}", i + 1);
        s.background.preset = Preset::ALL[i % Preset::ALL.len()];
        s.background.variant = Variant::ALL[i % 2];
        s.character.pose = Pose::ALL[i % Pose::ALL.len()];
        s.character.expression = Expression::ALL[i % Expression::ALL.len()];
        s.character.flip = i % 3 == 0;
        s.props = (0..2)
            .map(|k| Prop {
                kind: PropType::ALL[(2 * i + k) % PropType::ALL.len()],
                x: 0.3 + 0.4 * k as f64,
                y: 0.35,
                scale: 1.0,
                rotation_deg: None,
                text: Some("Texte d'essai".into()),
                color: None,
            })
            .collect();
        s.animations = vec![Animation {
            target: "prop:0".into(),
            kind: AnimType::ALL[i % AnimType::ALL.len()],
            start: 0.0,
            end: 0.9,
            easing: None,
            direction: Some(Direction::Top),
        }];
        if s.animations[0].kind == AnimType::TypeOn {
            s.animations[0].target = "text".into();
        }
        s.transition.kind = TransitionType::ALL[i % TransitionType::ALL.len()];
        sb.scenes.push(s);
    }
    studio_core::validate::check_storyboard(&sb).unwrap();
    let comp = Composition::estimate(sb, Format::Horizontal);
    let mut t = 0.0;
    while t < comp.duration() {
        raster::render(&comp.frame_svg(t), 480, 270).unwrap();
        t += 0.37;
    }
    for i in 0..comp.timings.len() {
        raster::render(&comp.scene_still_svg(i), 480, 270).unwrap();
    }
}

#[test]
#[ignore = "writes target/pose_sheet.png for a visual check"]
fn write_pose_sheet() {
    raster::render_png(
        &rig::sheet_svg(&rig::Marks::default()),
        std::path::Path::new("../../target/pose_sheet.png"),
    )
    .unwrap();
    let comp = demo_comp(Format::Vertical);
    for (i, t) in [0.5, 2.6, 7.0, 13.0].into_iter().enumerate() {
        raster::render_png(
            &comp.frame_svg(t),
            std::path::Path::new(&format!("../../target/frame_{i}.png")),
        )
        .unwrap();
    }
}

#[test]
fn brand_colours_replace_the_tobin_blues_in_one_pass() {
    use studio_render::scene::recolor;
    let map = [
        ("#0040FF", "#00D4FF".to_owned()),
        ("#00D4FF", "#FF0000".to_owned()),
    ];
    assert_eq!(
        recolor("a#0040FF b#00d4ff url(#x) #12", &map),
        "a#00D4FF b#FF0000 url(#x) #12"
    );

    let mut comp = demo_comp(Format::Vertical);
    comp.marks.primary = "#C0392B".into();
    comp.marks.accent = "#F1C40F".into();
    let svg = comp.frame_svg(1.5);
    assert!(svg.contains("#C0392B") && svg.contains("#F1C40F"));
    assert!(!svg.contains("#00D4FF"), "accent replaced everywhere");
}
