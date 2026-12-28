use lre_original_menu::{draw::Art, Layer, UiAssets};
use std::path::Path;
#[test]
fn original_cross_aspect_home_mouse_projection() {
    let a = UiAssets::load(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap();
    let mut m = a.menu(Layer::Main);
    for display in [[1280, 720], [1024, 768]] {
        let view = m.project_original_home(display).unwrap();
        assert_eq!(view.camera, "level2:463");
        assert_eq!(view.scaler, "level2:1610");
        assert_eq!(view.raycaster, "level2:1609");
        assert_eq!(view.elements.len(), 7);
        assert_eq!(view.buttons.len(), 5);
        let ratio = (display[0] as f32 / 900.).min(display[1] as f32 / 450.);
        assert_eq!(view.scale as f32, ratio);
        let list = view
            .elements
            .iter()
            .filter_map(|x| match &x.art {
                Art::Tmp { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(
            list,
            vec![
                "> Host",
                "> Join a crew",
                "> Settings",
                "> Credits",
                "> Quit"
            ]
        );
        let ids = [
            "level2:1611",
            "level2:1658",
            "level2:1693",
            "level2:1492",
            "level2:1630",
        ];
        let expected = [
            ("level2:1354", "> Host"),
            ("level2:1403", "> Join a crew"),
            ("level2:1398", "> Settings"),
            ("level2:1393", "> Credits"),
            ("level2:1404", "> Quit"),
        ];
        for (id, (graphic, label)) in ids.into_iter().zip(expected) {
            let actual = view
                .elements
                .iter()
                .find(|x| x.component == graphic)
                .expect(label);
            assert_eq!(
                view.mouse_hit(actual.bounds.midpoint()),
                Some(id),
                "hit source label {label} at {display:?}"
            );
            assert_eq!(actual.button.as_deref(), Some(id));
        }
        let title = view
            .elements
            .iter()
            .find(|x| x.component == "level2:1623")
            .unwrap();
        assert_eq!(view.mouse_hit(title.bounds.midpoint()), None);
        assert!(
            matches!(&title.art,Art::Sprite{sprite:Some(x),..} if x=="sharedassets2.assets:30")
        );
        assert_eq!(view.mouse_hit([f64::NAN, 0.]), None);
        assert_eq!(view.mouse_hit([-1., -1.]), None);
        assert!(view.elements.iter().enumerate().all(|(i, x)| x.depth == i));
        // Untouched original Graphics are ordered from parent Image then sibling HeaderImage then labels.
        assert_eq!(view.elements[0].component, "level2:1504");
        assert_eq!(view.elements[1].component, "level2:1623");
        let text = view
            .elements
            .iter()
            .find(|x| x.component == "level2:1398")
            .unwrap();
        assert!(
            matches!(&text.art,Art::Tmp{font:Some(font),material:Some(mat),font_rgba,..} if font=="sharedassets0.assets:60" && mat=="sharedassets0.assets:2" && font_rgba[1]>0.56)
        );
        let clicked = *view
            .elements
            .iter()
            .find(|x| x.component == "level2:1398")
            .unwrap()
            .bounds
            .midpoint()
            .first()
            .unwrap();
        assert!(clicked > 1.0 && clicked < display[0] as f64);
    }
    let v = m.project_original_home([1280, 720]).unwrap();
    let click = v
        .elements
        .iter()
        .find(|x| x.component == "level2:1398")
        .unwrap()
        .bounds
        .midpoint();
    m.press(v.mouse_hit(click).unwrap(), None).unwrap();
    assert!(m.active("level2:215").unwrap());
    assert!(
        m.project_original_home([1280, 720]).is_err(),
        "no false home layer or click-through when original settings are foreground"
    );
}
