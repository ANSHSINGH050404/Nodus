//! Launch a disposable workspace without changing the user's session file.
//! cargo run --locked --example writing_smoke -- <workspace> <state-file>
fn main() {
    let mut args = std::env::args_os().skip(1);
    let workspace = std::path::absolute(args.next().expect("workspace folder")).unwrap();
    let state_path =
        std::path::absolute(args.next().expect("state file outside the workspace")).unwrap();
    assert!(
        !state_path.starts_with(&workspace),
        "State must stay outside the workspace"
    );
    let mut state = nodus::persistence::AppState::load_from(&state_path);
    state.last_workspace = Some(workspace.clone());
    state.recent_workspaces = vec![workspace];
    nodus::app::run_with_state(state);
}
