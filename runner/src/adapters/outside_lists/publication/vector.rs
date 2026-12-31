//! Validate the shape of the supplied vector. Never derive a score.
use std::collections::HashSet;

const V2: &str = "AV:NAL AC:LMH Au:MSN C:NPC I:NPC A:NPC E:U,POC,F,H,ND RL:OF,TF,W,U,ND RC:UC,UR,C,ND CDP:N,L,LM,MH,H,ND TD:N,L,M,H,ND CR:L,M,H,ND IR:L,M,H,ND AR:L,M,H,ND";
const V3: &str = "AV:NALP AC:LH PR:NLH UI:NR S:UC C:NLH I:NLH A:NLH E:XUPFH RL:XOTWU RC:XURC CR:XLMH IR:XLMH AR:XLMH MAV:XNALP MAC:XLH MPR:XNLH MUI:XNR MS:XUC MC:XNLH MI:XNLH MA:XNLH";
const V4: &str = "AV:NALP AC:LH AT:NP PR:NLH UI:NPA VC:HLN VI:HLN VA:HLN SC:HLN SI:HLN SA:HLN E:XAPU CR:XHML IR:XHML AR:XHML MAV:XNALP MAC:XLH MAT:XNP MPR:XNLH MUI:XNPA MVC:XNLH MVI:XNLH MVA:XNLH MSC:XNLH MSI:XNLHS MSA:XNLHS S:XNP AU:XNY R:XAUI V:XDC RE:XLMH U:X,Clear,Green,Amber,Red";

fn accepts(options: &str, value: &str) -> bool {
    if options.contains(',') {
        options.split(',').any(|allowed| value == allowed)
    } else {
        value.len() == 1 && options.contains(value)
    }
}

pub(super) fn valid(version: &str, kind: &str, vector: &str) -> bool {
    if vector.len() > 512 {
        return false;
    }
    let (fields, required) = match version {
        "2.0" => (V2, 6),
        "3.0" | "3.1" => (V3, 8),
        "4.0" => (V4, 11),
        _ => return false,
    };
    let allowed = match kind {
        "base" | "environmental" => true,
        "temporal" => version != "4.0",
        "threat" | "threat-environmental" => version == "4.0",
        _ => false,
    };
    if !allowed {
        return false;
    }
    let mut parts = vector.split('/');
    if version != "2.0" && parts.next().and_then(|s| s.strip_prefix("CVSS:")) != Some(version) {
        return false;
    }
    let mut seen = HashSet::new();
    let mut previous = None;
    for part in parts {
        let Some((name, value)) = part.split_once(':') else {
            return false;
        };
        let Some(index) = fields.split_ascii_whitespace().position(|f| {
            f.split_once(':')
                .is_some_and(|(key, options)| key == name && accepts(options, value))
        }) else {
            return false;
        };
        if !seen.insert(index) || (version == "4.0" && previous.is_some_and(|last| last >= index)) {
            return false;
        }
        previous = Some(index);
    }
    (0..required).all(|i| seen.contains(&i))
}
