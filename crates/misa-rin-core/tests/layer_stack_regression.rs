use misa_rin_core::MisaRinEngine;
use misa_rin_protocol::misarin::{CanvasCommands, Engine, WorkspaceCommands};

fn check_stack(engine: &MisaRinEngine, expected: &[&str], selected: &str) {
    let state = engine.state();
    assert_eq!(state.layer_count, expected.len() as i64);
    assert_eq!(state.layers.len(), expected.len());
    for (index, (layer, id)) in state.layers.iter().zip(expected).enumerate() {
        assert_eq!(layer.stack_index, index as i64);
        assert_eq!(layer.id, *id);
    }
    assert_eq!(state.selected_layer_id, selected);
    assert_eq!(state.active_layer_id, selected);
}

#[test]
fn layer_rows_keep_identity_through_selection_drag_rename_and_undo() {
    let dir = std::env::temp_dir().join(format!("misarin-layer-stack-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut engine = MisaRinEngine::with_user_data_dir(Some(dir.clone()));
    engine.add_layer().unwrap();
    let ids: Vec<_> = engine.state().layers.iter().map(|l| l.id.clone()).collect();
    let (a, b, c) = (&ids[0], &ids[1], &ids[2]);
    let history = engine.state().undo_count;
    for id in [b, c, b, a, c, a] {
        engine.select_layer(id.clone()).unwrap();
        check_stack(&engine, &[a, b, c], id);
    }
    assert_eq!(engine.state().undo_count, history);

    engine.reorder_layer(0, 2).unwrap();
    check_stack(&engine, &[b, c, a], a);
    assert_eq!(engine.state().undo_count, history + 1);
    let old = engine.state().active_layer_name.clone();
    assert!(engine.rename_layer(a.clone(), "  ".into()).is_err());
    engine.rename_layer(a.clone(), "  线稿  ".into()).unwrap();
    assert_eq!(engine.state().layers[2].name, "线稿");
    assert_eq!(engine.state().active_layer_name, "线稿");
    assert_eq!(engine.state().undo_count, history + 2);
    engine.undo().unwrap();
    assert_eq!(engine.state().active_layer_name, old);
    check_stack(&engine, &[b, c, a], a);
    engine.undo().unwrap();
    check_stack(&engine, &[a, b, c], a);
    engine.redo().unwrap();
    check_stack(&engine, &[b, c, a], a);
    engine.redo().unwrap();
    assert_eq!(engine.state().layers[2].name, "线稿");
    let _ = std::fs::remove_dir_all(dir);
}
