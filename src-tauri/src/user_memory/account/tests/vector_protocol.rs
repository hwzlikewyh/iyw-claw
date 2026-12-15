use super::super::{protocol::access, UserMemoryService};
use serde_json::json;

pub(super) async fn verify_vector_protocol(service: &UserMemoryService) {
    let auth = access().unwrap();
    let snapshot = service.account.data().unwrap();
    assert_eq!(snapshot.vector_spaces.len(), 2);
    let entry = &snapshot.items[0];
    for space in &snapshot.vector_spaces {
        let mut values = vec![0f32; space.dimensions];
        values[0] = 1.;
        let body =
            json!({"scope":snapshot.scope,"key":entry.key,"model":space.model,"values":values});
        let result = auth
            .request("vector", &body, &snapshot.scope)
            .await
            .unwrap();
        assert!(result.unchanged);
        let lookup = json!({"scope":snapshot.scope,"model":space.model,"values":values,"query":"没有共同词语","limit":1});
        let hits = auth
            .request("query", &lookup, &snapshot.scope)
            .await
            .unwrap();
        assert_eq!(hits.items.len(), 1);
        assert_eq!(hits.items[0].key, entry.key);
    }
}
