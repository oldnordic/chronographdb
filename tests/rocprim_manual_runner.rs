// Manual test runner to avoid COMGR crash from test framework
// This test uses a normal test function

use geographdb_prototype::build_store;

#[test]
fn test_knn_query_manual() {
    println!("Running manual k-NN test...");

    // Set environment to use CPU backend to avoid COMGR
    std::env::set_var("GEODB_BASE_PATH", "./data/rocprim_manual_test");
    std::env::set_var("GEODB_RESET", "1");

    let store = build_store(None).expect("Failed to build store");

    // Run a basic k-NN query
    let result = store.knn_query(0, 3);

    println!("k-NN query result: {:?}", result);

    // Verify it's deterministic
    let result2 = store.knn_query(0, 3);
    assert_eq!(result, result2, "k-NN query should be deterministic");

    println!("Test passed!");
}
