use super::{StateError, home_of, state_unusable};
use std::ffi::OsStr;
use std::path::PathBuf;

#[test]
fn the_state_home_is_an_absolute_xdg_state_home() {
    assert_eq!(
        home_of(Some(OsStr::new("/x/state")), Some(OsStr::new("/home/ada"))).unwrap(),
        PathBuf::from("/x/state")
    );
}

#[test]
fn the_state_home_falls_back_to_home_for_an_unset_empty_or_relative_xdg_state_home() {
    for xdg in [None, Some(OsStr::new("")), Some(OsStr::new("state"))] {
        assert_eq!(
            home_of(xdg, Some(OsStr::new("/home/ada"))).unwrap(),
            PathBuf::from("/home/ada/.local/state"),
            "{xdg:?}"
        );
    }
}

#[test]
fn the_state_home_is_refused_when_neither_variable_is_usable() {
    for home in [None, Some(OsStr::new("")), Some(OsStr::new("home"))] {
        assert!(
            matches!(home_of(None, home), Err(StateError::NoStateHome)),
            "{home:?}"
        );
    }
}

#[test]
fn a_state_error_gives_the_path_it_names_and_none_when_it_names_no_path() {
    let newer = StateError::Newer {
        path: PathBuf::from("/state/flare/login.json"),
        version: 2,
    };
    let failed = state_unusable(&newer);
    let crate::codes::Failed::StateUnusable { path, problem } = failed else {
        panic!("{failed:?}");
    };
    assert_eq!(path.as_deref(), Some("/state/flare/login.json"));
    assert_eq!(
        problem,
        "/state/flare/login.json has version 2, which this flare cannot read; upgrade flare"
    );
    let crate::codes::Failed::StateUnusable { path, problem } =
        state_unusable(&StateError::NoStateHome)
    else {
        panic!("another failure");
    };
    assert_eq!(path, None);
    assert_eq!(
        problem,
        "neither XDG_STATE_HOME nor HOME is an absolute path, so flare has no state directory"
    );
}
