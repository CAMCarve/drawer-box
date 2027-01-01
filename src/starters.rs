//! Starter drawers: common drawers to begin from. A starter fills in the fields it sets and holds
//! them while it is picked; Custom lets them be edited from there. Each is sized by its opening, so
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

/// The form with the picked starter's values over it.
pub fn with_starter(p: &Value) -> Value {
    let mut p = p.clone();
    if let (Some(st), Some(o)) = (picked(&p), p.as_object_mut()) {
        for (k, v) in st.values {
            o.insert((*k).to_string(), json!(v));
        }
    }
    p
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
            let p = with_starter(&json!({"starter": st.key, "width": "99"}));
            assert_eq!(p["width"], json!(st.values[2].1), "{}: the starter's width holds", st.key);
            let s = Spec::from_form(&p).unwrap();
            let (warnings, _) = s.slide.check(&s);
            assert!(warnings.is_empty(), "{}: {warnings:?}", st.key);
            assert!(crate::suggest::all(&s, true).is_empty(), "{}: {:?}", st.key, crate::suggest::all(&s, true));
        }
        assert!(picked(&json!({"starter": "custom"})).is_none());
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
