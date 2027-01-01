//! Starter drawers: common drawers to begin from. In the dialog a starter fills in the fields it
//! sets and holds them while it is picked; Custom lets them be edited from there. A run fills in
//! only the fields the form leaves out: a size entered is never replaced, and where it differs from
//! the starter's the reply says so. Each is sized by its opening, so
//! its slide fills in the clearances from the maker's sheet.

use serde_json::{Value, json};

pub struct Starter {
    pub key: &'static str,
    pub title: &'static str,
    /// Each field it sets, with its value.
    pub values: &'static [(&'static str, &'static str)],
}

/// The fields a starter sets.
pub const FIELDS: [&str; 9] = ["units", "size_by", "width", "height", "depth", "thickness", "bottom_thickness", "slide", "joint"];

pub const STARTERS: [Starter; 4] = [
    Starter {
        key: "kitchen_in",
        title: "Kitchen base drawer: 1/2 in sides, 1/4 in bottom, Blum 563H, dados (inches)",
        values: &[
            ("units", "in"),
            ("size_by", "opening"),
            ("width", "18 in"),
            ("height", "6 in"),
            ("depth", "22 in"),
            ("thickness", "1/2 in"),
            ("bottom_thickness", "1/4 in"),
            ("slide", "blum_563h"),
            ("joint", "dado"),
        ],
    },
    Starter {
        key: "kitchen_mm",
        // Blum's sheet takes sides 13 to 16 mm thick: 15 mm, not 12.
        title: "Kitchen base drawer: 15 mm sides, 6 mm bottom, Blum 563H, dados (mm)",
        values: &[
            ("units", "mm"),
            ("size_by", "opening"),
            ("width", "450 mm"),
            ("height", "150 mm"),
            ("depth", "560 mm"),
            ("thickness", "15 mm"),
            ("bottom_thickness", "6 mm"),
            ("slide", "blum_563h"),
            ("joint", "dado"),
        ],
    },
    Starter {
        key: "shop_in",
        title: "Shop drawer: 3/4 in sides, 1/4 in bottom, Accuride 3832E, box joints (inches)",
        values: &[
            ("units", "in"),
            ("size_by", "opening"),
            ("width", "17 in"),
            ("height", "7 in"),
            ("depth", "22 in"),
            ("thickness", "3/4 in"),
            ("bottom_thickness", "1/4 in"),
            ("slide", "accuride_3832e"),
            ("joint", "box"),
        ],
    },
    Starter {
        key: "shop_mm",
        title: "Shop drawer: 18 mm sides, 6 mm bottom, Accuride 3832E, box joints (mm)",
        values: &[
            ("units", "mm"),
            ("size_by", "opening"),
            ("width", "450 mm"),
            ("height", "180 mm"),
            ("depth", "560 mm"),
            ("thickness", "18 mm"),
            ("bottom_thickness", "6 mm"),
            ("slide", "accuride_3832e"),
            ("joint", "box"),
        ],
    },
];

/// The starter the form picks, if any.
pub fn picked(p: &Value) -> Option<&'static Starter> {
    let key = p["starter"].as_str()?;
    STARTERS.iter().find(|s| s.key == key)
}

/// The form with the picked starter's values in the fields it leaves out (or empty).
pub fn with_starter(p: &Value) -> Value {
    let mut p = p.clone();
    if let (Some(st), Some(o)) = (picked(&p), p.as_object_mut()) {
        for (k, v) in st.values {
            let blank = o.get(*k).is_none_or(|e| e.is_null() || e.as_str().is_some_and(|t| t.trim().is_empty()));
            if blank {
                o.insert((*k).to_string(), json!(v));
            }
        }
    }
    p
}

/// The form as the dialog shows it while a starter is picked: the starter's values in its fields,
/// which the dialog holds. Only the dialog's hook reads it.
pub fn held(p: &Value) -> Value {
    let mut p = p.clone();
    if let (Some(st), Some(o)) = (picked(&p), p.as_object_mut()) {
        for (k, v) in st.values {
            o.insert((*k).to_string(), json!(v));
        }
    }
    p
}

/// The fields a starter sets that hold lengths.
const LENGTHS: [&str; 5] = ["width", "height", "depth", "thickness", "bottom_thickness"];

/// What the run says where the form has a value the picked starter would have set otherwise:
/// the entered one is used. `filled` is the form as [`with_starter`] fills it in.
pub fn differences(filled: &Value) -> Vec<String> {
    let Some(st) = picked(filled) else { return Vec::new() };
    let k = if filled["units"].as_str() == Some("mm") { 1.0 } else { 25.4 };
    let mm = |t: &str| crate::form::parse_amount(t).map(|(v, u)| v * u.unwrap_or(k));
    st.values
        .iter()
        .filter_map(|(key, want)| {
            let got = filled[*key].as_str().unwrap_or_default();
            let same =
                if LENGTHS.contains(key) { matches!((mm(got), mm(want)), (Some(a), Some(b)) if (a - b).abs() < 1e-6) } else { got.trim() == *want };
            (!same).then(|| format!("the {} starter has {key} {want}; the {got} entered is used", st.title))
        })
        .collect()
}

/// The dialog's patches: each field a starter sets, filled in and held while one is picked, and
/// editable with Custom.
pub fn patches(values: &Value, out: &mut serde_json::Map<String, Value>) {
    let st = picked(values);
    for field in FIELDS {
        let mut patch = out.remove(field).unwrap_or_else(|| json!({}));
        match st.and_then(|s| s.values.iter().find(|(k, _)| *k == field)) {
            Some((_, v)) => {
                patch["value"] = json!(v);
                patch["enabled"] = json!(false);
            }
            None => patch["enabled"] = json!(true),
        }
        out.insert(field.to_string(), patch);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawer::Spec;

    #[test]
    fn every_starter_sets_every_field_and_makes_a_drawer_with_nothing_to_say() {
        for st in &STARTERS {
            assert_eq!(st.values.iter().map(|(k, _)| *k).collect::<Vec<_>>(), FIELDS, "{}", st.key);
            let p = with_starter(&json!({"starter": st.key}));
            assert!(differences(&p).is_empty(), "{}", st.key);
            let s = Spec::from_form(&p).unwrap();
            let (warnings, _) = s.slide.check(&s);
            assert!(warnings.is_empty(), "{}: {warnings:?}", st.key);
            assert!(crate::suggest::all(&s, true).is_empty(), "{}: {:?}", st.key, crate::suggest::all(&s, true));
        }
        assert!(picked(&json!({"starter": "custom"})).is_none());
    }

    #[test]
    fn an_entered_size_is_never_replaced_and_is_said() {
        let p = with_starter(&json!({"starter": "kitchen_mm", "width": "600 mm", "height": "", "thickness": "15"}));
        assert_eq!(p["width"], "600 mm", "the entered width stands");
        assert_eq!(p["height"], "150 mm", "an empty field is filled in");
        assert_eq!(
            differences(&p),
            vec![
                "the Kitchen base drawer: 15 mm sides, 6 mm bottom, Blum 563H, dados (mm) starter has width 450 mm; the 600 mm entered is used"
                    .to_string()
            ],
            "15 is the starter's 15 mm, in the form's mm"
        );
    }

    #[test]
    fn the_dialog_offers_every_starter() {
        let m: Value = serde_json::from_str(include_str!("../plugin.json")).unwrap();
        let offered = &m["runtime"]["entries"][0]["input_schema"]["properties"]["starter"]["oneOf"];
        let got: Vec<(&str, &str)> =
            offered.as_array().unwrap().iter().map(|o| (o["const"].as_str().unwrap(), o["title"].as_str().unwrap())).collect();
        let mut want = vec![("custom", "Custom: the sizes below")];
        want.extend(STARTERS.iter().map(|s| (s.key, s.title)));
        assert_eq!(got, want);
    }

    #[test]
    fn a_starter_holds_its_fields_and_custom_frees_them() {
        let mut out = serde_json::Map::new();
        patches(&json!({"starter": "shop_mm"}), &mut out);
        assert_eq!(out["width"], json!({"value": "450 mm", "enabled": false}));
        let mut out = serde_json::Map::new();
        out.insert("width".into(), json!({"default": "16 in"}));
        patches(&json!({"starter": "custom"}), &mut out);
        assert_eq!(out["width"], json!({"default": "16 in", "enabled": true}));
    }
}
