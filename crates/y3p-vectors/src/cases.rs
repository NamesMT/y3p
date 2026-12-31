//! The cases of one area.

use std::collections::BTreeSet;

use serde_json::{Value as Json, json};
use y3p_core::Error;

use crate::output;
use crate::run::run;

#[derive(Default)]
pub struct Cases {
    cases: Vec<Json>,
    names: BTreeSet<String>,
    /// Where the core does not do what the case says.
    wrong: Vec<String>,
}

impl Cases {
    /// What must come out.
    pub fn gives(&mut self, name: impl Into<String>, input: Json, expect: Json) {
        let name = name.into();
        let case = json!({ "name": name, "input": input, "expect": expect });
        assert!(
            self.names.insert(name.clone()),
            "two cases are named {name}"
        );
        self.cases.push(case);
    }

    /// What must be refused, with the error in the spec.
    pub fn refused(&mut self, name: impl Into<String>, input: Json, error: Error) {
        self.gives(name, input, json!({ "error": format!("{error:?}") }));
    }

    /// Runs the input with the core. `hand` has what the spec says about the result, written by
    /// hand: a place in it, such as `/notes/3`, and what must be there, or `null` for nothing.
    pub fn runs(&mut self, area: &str, name: impl Into<String>, input: Json, hand: Json) -> Json {
        let name = name.into();
        let result = run(area, input.clone()).unwrap();
        for (place, expect) in hand.as_object().unwrap() {
            let found = result.pointer(place).unwrap_or(&Json::Null);
            if found != expect {
                let wrong = format!("{name}: {place} is {found}, not {expect}, in {result}");
                self.wrong.push(wrong);
            }
        }
        self.gives(name, input, result.clone());
        result
    }

    /// The same for an input that must be refused.
    pub fn stops(&mut self, area: &str, name: impl Into<String>, input: Json, error: Error) {
        let name = name.into();
        let result = run(area, input.clone()).unwrap();
        let expect = json!({ "error": format!("{error:?}") });
        if result != expect {
            self.wrong
                .push(format!("{name}: {result} instead of {expect}"));
        }
        self.refused(name, input, error);
    }

    pub fn into_text(self) -> String {
        assert!(self.wrong.is_empty(), "{}", self.wrong.join("\n"));
        output::text(&json!({ "format": "0002", "cases": self.cases }))
    }
}

/// A JSON object with the pairs of both.
pub fn with(mut json: Json, more: Json) -> Json {
    let Json::Object(more) = more else {
        panic!("not an object: {more}");
    };
    json.as_object_mut().unwrap().extend(more);
    json
}
