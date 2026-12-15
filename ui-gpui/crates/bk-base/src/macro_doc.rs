//! The macro editor accepts extension fields and partially filled steps.
//! The vault model remains responsible for validation, ranges and legacy coercion.
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MacroDocument {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steps: Option<Vec<MacroStep>>,
    #[serde(flatten)]
    pub options: Map<String, Value>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MacroStep {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(flatten)]
    pub arguments: Map<String, Value>,
}

/// Invalid or legacy shapes must reach the existing validator unchanged.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Draft<T> {
    Document(T),
    Legacy(Value),
}

impl<T: serde::de::DeserializeOwned + Serialize> From<Value> for Draft<T> {
    fn from(value: Value) -> Self {
        if let Ok(doc) = serde_json::from_value::<T>(value.clone())
            && serde_json::to_value(&doc).ok().as_ref() == Some(&value)
        {
            return Self::Document(doc);
        }
        Self::Legacy(value)
    }
}

pub type MacroDraft = Draft<MacroDocument>;
pub type TestDraft = Draft<MacroStep>;

/// Only the free-form editor needs a JSON projection, built once per settings snapshot.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct MacroLibrary {
    pub documents: Vec<MacroDraft>,
    #[serde(skip)]
    editor: std::sync::OnceLock<Vec<Value>>,
}

impl Clone for MacroLibrary {
    fn clone(&self) -> Self {
        Self {
            documents: self.documents.clone(),
            editor: Default::default(),
        }
    }
}
impl PartialEq for MacroLibrary {
    fn eq(&self, other: &Self) -> bool {
        self.documents == other.documents
    }
}
impl FromIterator<Value> for MacroLibrary {
    fn from_iter<I: IntoIterator<Item = Value>>(iter: I) -> Self {
        Self {
            documents: iter.into_iter().map(Into::into).collect(),
            editor: Default::default(),
        }
    }
}
impl MacroLibrary {
    pub fn editor(&self) -> &[Value] {
        self.editor.get_or_init(|| {
            self.documents
                .iter()
                .map(|d| serde_json::to_value(d).expect("macro document"))
                .collect()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn extensions_and_legacy_inputs_survive() {
        for raw in [
            json!({"id":"a","name":"x","steps":[{"kind":"wait","ms":7,"future":true}],"extra":2}),
            json!({"steps":null}),
            json!({"id":17}),
            Value::Null,
        ] {
            let doc = MacroDraft::from(raw.clone());
            assert_eq!(serde_json::to_value(doc).unwrap(), raw);
        }
    }
}
