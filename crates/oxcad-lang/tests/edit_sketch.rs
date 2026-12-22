use oxcad_lang::{load, set_value};

const PLATE: &str = r#"part "Plate" {
    params { h = 30 }
    sketch s {
        plane: XY
        point a at (0, 0)
        point b near (41, 1)
        point c near (39, 29)
        line bottom from a to b
        line right from b to c
        line back from c to a
        constrain {
            flat: horizontal(bottom)
            width: length(bottom, 40)   // outside
            height: distance(c, bottom, h)
        }
        constrain { corner: angle(bottom, right, 90) }
    }
    extrude base { profile: s, distance: 4 }
}
"#;

#[test]
fn set_value_reaches_the_dimensions_of_a_sketch() {
    for (name, value, from, to) in [
        ("width", "50", "length(bottom, 40)", "length(bottom, 50)"),
        ("height", "h / 2", "distance(c, bottom, h)", "distance(c, bottom, h / 2)"),
        ("corner", "80", "angle(bottom, right, 90)", "angle(bottom, right, 80)"),
        ("plane", "XZ", "plane: XY", "plane: XZ"),
    ] {
        let edited = set_value(PLATE, "s", name, value).unwrap();
        assert_eq!(edited, PLATE.replace(from, to));
        load(&edited).unwrap();
    }
}

#[test]
fn set_value_only_touches_a_dimension() {
    assert_eq!(set_value(PLATE, "s", "flat", "50").unwrap_err().code, "E0104");
    assert_eq!(set_value(PLATE, "base", "width", "50").unwrap_err().code, "E0104");
    for value in ["", "50, 3", "50) other: length(right, 3", "5 6"] {
        assert!(set_value(PLATE, "s", "width", value).is_err(), "{value}");
    }
}
