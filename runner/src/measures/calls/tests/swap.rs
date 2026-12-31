//! Swaps in positional calls with one known target.
use super::{Newness, Outcome, clear, found, judge, unknown};
const ROW: &str = "swapped-arguments";
const BEFORE: &str = "fn resize(width:u32,height:u32) {}\nfn render(width:u32,height:u32){\n    resize(width,height);\n}";
const AFTER: &str = "fn resize(width:u32,height:u32) {}\nfn render(width:u32,height:u32){\n    resize(height,width);\n}";

#[test]
fn the_call_line_names_an_exact_swap() {
    found(judge(ROW, "draw.rs", BEFORE, AFTER), 3, "resize", "exact");
    clear(&judge(ROW, "draw.rs", AFTER, BEFORE));
}

#[test]
fn reordered_python_keywords_are_explicit() {
    let code = "def render(width,height): pass\ndef run(width,height):\n    render(height=height,width=width)\n";
    clear(&judge(ROW, "draw.py", "", code));
}

#[test]
fn an_intentional_reversal_is_left_alone() {
    for name in [
        "swap",
        "transpose",
        "reverse",
        "swap_dimensions",
        "reverseOrder",
    ] {
        clear(&judge(ROW, "draw.rs", "", &AFTER.replace("render", name)));
    }
}

#[test]
fn one_mixup_in_a_long_list() {
    let code = "package main\nfunc send(x int,y int,w int,h int){}\nfunc draw(x int,y int,w int,h int){send(h,y,w,x)}";
    found(judge(ROW, "draw.go", "", code), 3, "send", "exact");
}

#[test]
fn a_common_prefix_can_hide_an_exchange() {
    let code = "function resize(width:number,height:number) {}\nfunction show(srcWidth:number,srcHeight:number){ resize(srcHeight,srcWidth); }";
    found(judge(ROW, "draw.ts", "", code), 2, "resize", "similar");
}

#[test]
fn one_sided_resemblance_is_not_an_exchange() {
    let code = "function resize(width:number,height:number) {}\nfunction show(size:number,height:number){ resize(height,size); }";
    clear(&judge(ROW, "draw.ts", "", code));
}

#[test]
fn an_old_call_on_a_different_line_stays_old() {
    let answer = judge(ROW, "draw.rs", AFTER, &format!("// moved\n{AFTER}"));
    assert!(
        matches!(answer,Outcome::Found{ref rows,..} if rows.len()==1 && rows[0].1==Newness::Old),
        "{answer:?}"
    );
}

#[test]
fn a_second_identical_swap_still_counts() {
    let new = AFTER.replace(
        "resize(height,width);",
        "resize(height,width);\n    resize(height,width);",
    );
    let answer = judge(ROW, "draw.rs", AFTER, &new);
    let Outcome::Found { rows, .. } = answer else {
        panic!("{answer:?}")
    };
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].1, Newness::Old);
    assert_eq!(rows[1].1, Newness::New);
    assert_eq!(rows[1].0.place.lines.unwrap().first, 4);
}

#[test]
fn a_parameter_order_change_reaches_the_caller() {
    let new = BEFORE.replace(
        "resize(width:u32,height:u32)",
        "resize(height:u32,width:u32)",
    );
    found(judge(ROW, "draw.rs", BEFORE, &new), 3, "resize", "exact");
}

#[test]
fn an_ambiguous_signature_cannot_prove_a_swap() {
    let code = "def size(width,height): pass\ndef size(height,width): pass\ndef paint(width,height):\n    size(height,width)\n";
    unknown(&judge(ROW, "draw.py", "", code));
}

#[test]
fn an_unrelated_missing_call_does_not_hide_the_known_one() {
    let code = format!("{AFTER}\nfn unrelated(){{other(1);}}");
    found(judge(ROW, "draw.rs", "", &code), 3, "resize", "exact");
}

#[test]
fn a_receiver_is_not_an_extra_positional_argument() {
    let code = "class Canvas:\n    def size(self,width,height): pass\n    def paint(self,width,height):\n        self.size(height,width)\n";
    found(judge(ROW, "draw.py", "", code), 4, "size", "exact");
}

#[test]
fn the_similarity_boundary_uses_both_improvements() {
    // 2/5 + 2/10 is the edge, 2/5 + 2/11 falls just below it.
    let code = "fn resize(width:u32,height:u32) {}\nfn show(){resize(src_new_final_height,a_b_c_d_e_f_g_h_width);}";
    found(judge(ROW, "draw.rs", "", code), 2, "resize", "similar");
    clear(&judge(
        ROW,
        "draw.rs",
        "",
        &code.replace("_h_width", "_h_i_width"),
    ));
}

#[test]
fn a_computed_argument_is_not_a_name() {
    let code = AFTER.replace("height,width", "height + 1,width");
    clear(&judge(ROW, "draw.rs", "", &code));
}

#[test]
fn a_spread_can_shift_every_later_position() {
    let code = "def size(tag,width,height,units): pass\ndef paint(tags,width,height):\n    size(*tags,height,width)\n";
    clear(&judge(ROW, "draw.py", "", code));
}
