use super::*;
use winit::event::{DeviceId, ElementState, WindowEvent};

fn mouse(e: &mut Editor, k: &mut Keys, state: Option<ElementState>, at: Vec2) {
    if let Some(state) = state {
        k.event(&WindowEvent::MouseInput {
            device_id: DeviceId::dummy(),
            button: MouseButton::Left,
            state,
        });
    }
    e.interact(k, at, &settings::Options::default());
    k.finish();
}

#[test]
fn drag_radius_and_point_are_each_one_undoable_edit() -> Result<()> {
    use ElementState::*;
    let mut doc = Document::new(36, 16)?;
    let group = doc.add_group("S")?;
    let slot = doc.add_group_layer(group, Decoration::Sounds)?;
    let i = doc.add_envelope("volume", 1, true)?;
    for time in [0, 1000] {
        doc.add_env_point(
            i,
            EnvPoint {
                time,
                curve: 1,
                values: [1024; 4],
                tangents: None,
            },
        )?;
    }
    let mut e = Editor::new(doc, "Art".into(), None);
    e.toggle_tree();
    e.visual.selected = Row {
        group,
        slot: Some(slot),
    };
    let mut k = Keys::new(vec2(1024., 720.));
    k.focused = true;
    let center = vec2(580., 300.);
    mouse(&mut e, &mut k, Some(Pressed), center);
    mouse(&mut e, &mut k, Some(Released), center);
    let before = e.doc.encode()?;
    let edge = center + vec2(128. * e.scale, 0.);
    let end = center + vec2(220. * e.scale, 0.);
    mouse(&mut e, &mut k, Some(Pressed), edge);
    mouse(&mut e, &mut k, None, end);
    assert_eq!(e.doc.encode()?, before);
    mouse(&mut e, &mut k, Some(Released), end);
    assert_eq!(
        e.doc.sound_layers()[0].sources[0].shape,
        SoundShape::Circle { radius: 220 }
    );
    let resized = e.doc.encode()?;
    e.visual.graph = true;
    mouse(&mut e, &mut k, Some(Pressed), vec2(250., 527.));
    mouse(&mut e, &mut k, None, vec2(320., 590.));
    assert_eq!(e.doc.encode()?, resized);
    mouse(&mut e, &mut k, Some(Released), vec2(320., 590.));
    let after = e.doc.encode()?;
    let p = Document::open(after.clone())?.envelopes()[0].points[0];
    assert_eq!(p.time, 0);
    assert_eq!(p.values, [482, 1024, 1024, 1024]);
    e.history(false);
    assert_eq!(e.doc.encode()?, resized);
    e.history(false);
    assert_eq!(e.doc.encode()?, before);
    e.history(true);
    e.history(true);
    assert_eq!(e.doc.encode()?, after);
    Ok(())
}

#[test]
fn tile_stroke_commits_on_release_and_leaves_physics_untouched() -> Result<()> {
    use ElementState::*;
    let mut doc = Document::new(36, 16)?;
    let group = doc.add_group("Decor")?;
    let slot = doc.add_group_layer(group, Decoration::Tiles)?;
    let mut e = Editor::new(doc, "Art".into(), None);
    e.toggle_tree();
    e.visual.selected = Row {
        group,
        slot: Some(slot),
    };
    let mut k = Keys::new(vec2(1024., 720.));
    k.focused = true;
    let before = e.doc.encode()?;
    let start = e.view().screen(vec2(112., 112.));
    let end = e.view().screen(vec2(144., 112.));
    mouse(&mut e, &mut k, Some(Pressed), start);
    mouse(&mut e, &mut k, None, end);
    assert_eq!(e.doc.encode()?, before);
    mouse(&mut e, &mut k, Some(Released), end);
    let reopened = Document::open(e.doc.encode()?)?;
    for x in [3, 4] {
        assert_eq!(reopened.tile_layer_tile(0, x, 3), Some([1, 0]));
        assert_eq!(reopened.cell(3 * 36 + x), Some([0, 0]));
    }
    e.history(false);
    assert_eq!(e.doc.encode()?, before);
    Ok(())
}

#[test]
fn failed_compound_edit_restores_document_and_history() -> Result<()> {
    let mut e = Editor::new(Document::new(36, 16)?, "Art".into(), None);
    let before = e.doc.encode()?;
    let result = e.edit_art(|d| {
        d.add_group("Empty")?;
        d.move_group_layer((0, 0), (1, 0))
    });
    assert!(result.is_err());
    assert_eq!(e.doc.encode()?, before);
    assert!(e.undo_kind.is_empty());
    assert!(!e.dirty);
    Ok(())
}
