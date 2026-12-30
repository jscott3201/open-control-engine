//! A named constant of a binding expression has the value that the block library limits a parameter with
//! (issue #1436).
//!
//! `oce-expr` and `oce-blocks` do not depend on each other, so each writes `Constants.small` of the
//! source once. This crate depends on both, and so holds the two to one value here.

use oce_expr::{BuiltinConst, EvalResult, ExprAst, Scope, eval_finite, parse};
use oce_model::Value;

/// A scope that binds no name: a constant reads none.
struct Empty;

impl Scope for Empty {
    fn lookup(&self, _name: &str) -> Option<&EvalResult> {
        None
    }
}

#[test]
fn small_in_an_expression_is_the_smallest_limit_of_the_block_library() {
    for text in ["small", "Buildings.Controls.OBC.CDL.Constants.small"] {
        let ast = parse(text).expect("a constant");
        assert!(
            matches!(ast, ExprAst::Const(BuiltinConst::Small)),
            "{text}: {ast:?}"
        );
        let Ok(EvalResult::Scalar(Value::Real(small))) = eval_finite(&ast, &Empty) else {
            panic!("`{text}` is a Real");
        };
        assert_eq!(small.to_bits(), oce_blocks::SMALL.to_bits(), "{text}");
    }
}
