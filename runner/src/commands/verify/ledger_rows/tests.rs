use crate::fixture::Fixture;
use serde_json::json;

#[test]
fn keep_both_distances_for_each_declared_feature_in_scheduled_history() {
    let folder = Fixture::new("scheduled-samples");
    for count in [11, 128] {
        let mut found = Vec::new();
        for index in 0..count {
            for metric in ["KS", "W1"] {
                let part = if count == 128 {
                    "a".repeat(128)
                } else {
                    "items".to_owned()
                };
                let item = format!("{part} / field{index} / winter / kg / {metric}");
                found.push(json!({"item":item,"path":null,"value":{"bound":"exact","number":0.5,"text":"0.5"}}));
            }
        }
        let profile = json!({"rows":[
            {"row":"distribution-distance","found":found},
            {"row":"decoupling-m-score","found":found}
        ]});
        std::fs::write(folder.root().join("profile.json"), profile.to_string()).unwrap();
        let saved = super::values(folder.root());
        assert_eq!(saved.len(), count * 2);
        assert!(saved.iter().all(|(id, _, _)| id == "distribution-distance"));
        if count == 11 {
            assert_eq!(saved[1].1, "items / field0 / winter / kg / W1");
        } else {
            assert!(serde_json::to_vec(&saved).unwrap().len() * 20 < 1 << 20);
            assert_ne!(saved[0].1, saved[1].1);
        }
    }
}
