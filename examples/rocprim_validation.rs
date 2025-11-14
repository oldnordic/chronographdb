// Standalone binary for rocPRIM validation
// Run with: cargo run --example rocprim_validation --features rocm-acceleration

use geographdb_prototype::build_store;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("=== rocPRIM Validation (Standalone Binary) ===\n");

    // Configure test environment
    std::env::set_var("GEODB_BASE_PATH", "./data/rocprim_validation");
    std::env::set_var("GEODB_RESET", "1");

    println!("Building store...");
    let store = build_store()?;

    println!("Running k-NN query...");
    let result = store.knn_query(0, 3);
    println!("Result 1: {:?}", result);

    // Verify determinism
    let result2 = store.knn_query(0, 3);
    println!("Result 2: {:?}", result2);

    if result == result2 {
        println!("\n✓ Test PASSED: Results are deterministic");
        Ok(())
    } else {
        eprintln!("\n✗ Test FAILED: Results differ!");
        std::process::exit(1);
    }
}
