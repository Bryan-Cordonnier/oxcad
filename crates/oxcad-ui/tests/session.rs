//! Editing without a screen: the files on the disk, the rebuild thread, picking.

use oxcad_model::{EdgeQueryKind, FaceName, FaceRole};
use oxcad_ui::camera::Camera;
use oxcad_ui::document::{Document, SaveError};
use oxcad_ui::scene::{Hit, Selection};
use oxcad_ui::session::{Session, Slot, Target, export_stl};
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const BRACKET: &str = include_str!("../../../examples/equerre.part");

/// A folder of its own for each test, removed at the end.
struct Folder(PathBuf);

impl Folder {
    fn new(test: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("oxcad-{test}-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("p.part"), BRACKET).unwrap();
        Self(folder)
    }

    fn part(&self) -> PathBuf {
        self.0.join("p.part")
    }

    fn text(&self) -> String {
        fs::read_to_string(self.part()).unwrap()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn wait(session: &mut Session) {
    let start = Instant::now();
    while session.is_rebuilding() {
        assert!(start.elapsed() < Duration::from_secs(60), "the rebuild never ends");
        session.poll();
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn opened(folder: &Folder) -> Session {
    let mut session = Session::new(|| {});
    session.open(&folder.part()).unwrap();
    wait(&mut session);
    assert!(session.is_up_to_date());
    session
}

fn feature(name: &str) -> Target {
    Target::Feature(name.into())
}

fn volume(session: &Session) -> f64 {
    session.scene.as_ref().unwrap().report.volume
}

#[test]
fn a_dimension_changes_the_file_then_undo_and_redo() {
    let folder = Folder::new("dimension");
    let mut session = opened(&folder);
    let before = volume(&session);
    session.edit(Target::Params);
    session.enter(Slot::Param("leg".into()), 70.);
    let edited = BRACKET.replace("leg = 50 ", "leg = 70 ");
    assert_eq!(folder.text(), edited);
    wait(&mut session);
    let after = volume(&session);
    assert!(after > before);

    session.undo();
    assert_eq!(folder.text(), BRACKET);
    session.redo();
    assert_eq!(folder.text(), edited);
    session.undo();
    wait(&mut session);
    assert_eq!(volume(&session), before);
    assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 1, "a temporary file is left");
}

#[test]
fn cancel_goes_back_and_can_be_undone() {
    let folder = Folder::new("cancel");
    let mut session = opened(&folder);
    session.edit(feature("soft_edges"));
    session.enter(Slot::Field("soft_edges".into(), "distance"), 0.4);
    session.enter(Slot::Field("soft_edges".into(), "distance"), 0.5);
    let edited = folder.text();
    session.cancel();
    assert_eq!(folder.text(), BRACKET);
    assert!(session.editing.is_none());
    session.undo();
    assert_eq!(folder.text(), edited);
}

#[test]
fn a_linked_value_asks_first() {
    let folder = Folder::new("linked");
    let mut session = opened(&folder);
    session.edit(feature("inner_round"));
    let radius = Slot::Field("inner_round".into(), "radius");
    session.enter(radius.clone(), 5.);
    assert_eq!(folder.text(), BRACKET, "nothing changes before the answer");
    session.accept();
    session.edit(Target::Params);
    assert!(session.question().is_some(), "the question cannot be skipped");
    session.answer(true);
    assert_eq!(folder.text(), BRACKET.replace("inner_r = 6 ", "inner_r = 5 "));
    session.enter(radius, 4.);
    session.answer(false);
    assert!(folder.text().contains("radius: 4\n"));

    session.edit(feature("outer_round"));
    session.enter(Slot::Field("outer_round".into(), "radius"), 8.);
    assert_eq!(session.question().unwrap().param, None, "a calculation has no single parameter to change");
    session.back();
    assert!(folder.text().contains("inner_r + t"));
}

#[test]
fn one_hole_moves_and_the_rest_of_the_list_stays() {
    let folder = Folder::new("hole");
    let mut session = opened(&folder);
    session.edit(feature("wall_holes"));
    session.enter(Slot::HoleAt("wall_holes".into(), 0, 1), -6.5);
    session.set_hole_size("wall_holes", "M4");
    let (legs, walls) = BRACKET.split_once("hole wall_holes").unwrap();
    let walls = walls.replace("(0, -8), (0, 8)", "(0, -6.5), (0, 8)").replace("M5", "M4");
    assert_eq!(folder.text(), format!("{legs}hole wall_holes{walls}"));
}

#[test]
fn a_wrong_dimension_keeps_the_last_valid_part() {
    let folder = Folder::new("wrong");
    let mut session = opened(&folder);
    let before = volume(&session);
    session.edit(Target::Params);
    session.enter(Slot::Param("inner_r".into()), 60.);
    wait(&mut session);
    assert!(session.build_error.is_some() && !session.is_up_to_date());
    assert_eq!(volume(&session), before);
    session.enter(Slot::Param("inner_r".into()), 5.);
    wait(&mut session);
    assert!(session.is_up_to_date());
}

#[test]
fn never_overwrites_what_somebody_else_wrote() {
    let folder = Folder::new("elsewhere");
    let mut document = Document::open(&folder.part()).unwrap();
    let theirs = BRACKET.replace("w = 30", "w = 31");
    fs::write(folder.part(), &theirs).unwrap();
    assert!(document.set("params", "leg", "60").unwrap());
    assert_eq!(document.save(false), Err(SaveError::ChangedElsewhere));
    assert!(!document.is_saved());
    assert_eq!(folder.text(), theirs);
    document.save(true).unwrap();
    assert_eq!(folder.text(), BRACKET.replace("leg = 50", "leg = 60"));
}

#[cfg(unix)]
#[test]
fn saving_keeps_links_and_permissions() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let folder = Folder::new("link");
    fs::set_permissions(folder.part(), fs::Permissions::from_mode(0o640)).unwrap();
    let link = folder.0.join("link.part");
    symlink(folder.part(), &link).unwrap();
    let mut document = Document::open(&link).unwrap();
    document.set("params", "leg", "60").unwrap();
    document.save(false).unwrap();
    assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
    assert_eq!(fs::metadata(folder.part()).unwrap().permissions().mode() & 0o777, 0o640);
}

#[test]
fn a_file_oxcad_cannot_read_yet_is_opened_with_a_reason() {
    let folder = Folder::new("planned");
    let text = BRACKET.replace("units: mm", "units: inch");
    fs::write(folder.part(), &text).unwrap();
    let mut session = Session::new(|| {});
    session.open(&folder.part()).unwrap();
    assert!(session.build_error.is_some() && session.scene.is_none() && !session.is_rebuilding());
    session.edit(Target::Params);
    assert!(session.editing.is_none());
    assert_eq!(folder.text(), text);
}

#[test]
fn a_part_that_uses_another_one() {
    let folder = Folder::new("uses");
    fs::write(folder.0.join("other.part"), "part \"O\" { params { leg = 60 } }").unwrap();
    let start = BRACKET.find("params {").unwrap();
    let text = format!("{}use \"other.part\" as o\n{}", &BRACKET[..start], &BRACKET[start..]);
    fs::write(folder.part(), text.replace("leg = 50", "leg = o.leg")).unwrap();
    let mut session = opened(&folder);
    let bounds = session.scene.as_ref().unwrap().report.bounds;
    assert!((0..3).any(|i| (bounds[1][i] - bounds[0][i] - 60.).abs() < 1e-6), "{bounds:?}");
    // The value of the other part is not offered to be changed from here.
    session.edit(Target::Params);
    session.enter(Slot::Param("leg".into()), 70.);
    assert_eq!(session.editing.as_ref().unwrap().question.as_ref().unwrap().param, None);
}

#[test]
fn picking_through_the_screen() {
    let folder = Folder::new("pick");
    let session = opened(&folder);
    let scene = session.scene.as_ref().unwrap();
    let side = |s: &str| FaceName { feature: "base".into(), role: FaceRole::Side(s.into()) };
    let pick = |camera: &Camera, p: [f32; 3]| {
        let at = camera.project(p);
        scene.pick(camera, [at[0], at[1]]).and_then(|hit| scene.select(hit))
    };
    // The top of the horizontal leg seen from above, its underside from below: the nearest face wins.
    let above = Camera { yaw: 0.3, pitch: 1.2, scale: 0.1, ..Camera::default() };
    let below = Camera { pitch: -1.2, ..above };
    assert_eq!(pick(&above, [35., 2., 4.]), Some(Selection::Face(side("c"))));
    assert_eq!(pick(&below, [35., 2., 0.]), Some(Selection::Face(side("a"))));
    // Through a hole there is nothing.
    let straight = Camera { yaw: 0., pitch: std::f32::consts::FRAC_PI_2, scale: 0.1, ..Camera::default() };
    assert_eq!(pick(&straight, [27., 8., 4.]), None);
    // The edge between the top and the end of the leg, chosen again by name after a rebuild.
    let edge = Selection::Edge(EdgeQueryKind::Between(side("b"), side("c")));
    assert_eq!(pick(&above, [50., 3., 4.]), Some(edge.clone()));
    assert!(matches!(scene.find(&edge), Some(Hit::Edge(_))));
    // The same place from below: this edge is hidden, the underside or its own edge is there instead.
    assert_ne!(pick(&below, [49., 3., 4.]), Some(edge));
}

#[test]
fn stl_has_every_triangle() {
    let folder = Folder::new("stl");
    let session = opened(&folder);
    let scene = session.scene.as_ref().unwrap();
    let path = folder.0.join("p.stl");
    export_stl(scene, &path).unwrap();
    assert_eq!(fs::metadata(&path).unwrap().len() as usize, 84 + 50 * scene.mesh.triangles.len());
}
