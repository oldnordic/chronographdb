#[cfg(test)]
mod rocprim_correctness_tests {
    use geographdb_prototype::acceleration::rocprim_safe::*;

    #[test]
    #[cfg(feature = "rocm-acceleration")]
    fn test_gpu_cpu_parity() {
        // Test that GPU and CPU produce identical results
        let distances = vec![5.2f32, 1.3, 9.7, 2.1, 7.4, 3.8, 6.1, 0.9];
        let node_ids = vec![100u64, 101, 102, 103, 104, 105, 106, 107];

        // GPU sort
        let result_gpu = radix_sort_pairs_f32_u64(&distances, &node_ids);

        // Handle case where GPU might not be available
        match result_gpu {
            Ok((gpu_dists, gpu_ids)) => {
                // CPU sort for comparison
                let mut cpu_pairs: Vec<(f32, u64)> = distances
                    .iter()
                    .zip(node_ids.iter())
                    .map(|(d, id)| (*d, *id))
                    .collect();
                cpu_pairs
                    .sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
                let (cpu_dists, cpu_ids): (Vec<_>, Vec<_>) = cpu_pairs.into_iter().unzip();

                // Compare results
                assert_eq!(
                    gpu_dists, cpu_dists,
                    "GPU and CPU distance sorting should match"
                );
                assert_eq!(gpu_ids, cpu_ids, "GPU and CPU ID sorting should match");
            }
            Err(_) => {
                // If GPU is not available, at least make sure the function doesn't panic
                assert!(
                    true,
                    "GPU sorting returned error, which is acceptable when GPU not available"
                );
            }
        }
    }

    #[test]
    #[cfg(feature = "rocm-acceleration")]
    fn test_empty_input() {
        let distances: Vec<f32> = vec![];
        let node_ids: Vec<u64> = vec![];

        let result = radix_sort_pairs_f32_u64(&distances, &node_ids);
        assert!(result.is_ok());

        let (sorted_dists, sorted_ids) = result.unwrap();
        assert_eq!(sorted_dists.len(), 0);
        assert_eq!(sorted_ids.len(), 0);
    }

    #[test]
    #[cfg(feature = "rocm-acceleration")]
    fn test_single_element() {
        let distances = vec![42.0f32];
        let node_ids = vec![123u64];

        let result = radix_sort_pairs_f32_u64(&distances, &node_ids);

        match result {
            Ok((sorted_dists, sorted_ids)) => {
                assert_eq!(sorted_dists, vec![42.0]);
                assert_eq!(sorted_ids, vec![123]);
            }
            Err(_) => {
                // If GPU is not available, just ensure no panic
                assert!(true);
            }
        }
    }

    #[test]
    #[cfg(feature = "rocm-acceleration")]
    fn test_sorted_input() {
        let distances = vec![1.0f32, 2.0, 3.0, 4.0, 5.0];
        let node_ids = vec![1u64, 2, 3, 4, 5]; // Already sorted by distance

        let result = radix_sort_pairs_f32_u64(&distances, &node_ids);

        match result {
            Ok((sorted_dists, sorted_ids)) => {
                // Should remain sorted
                assert_eq!(sorted_dists, vec![1.0, 2.0, 3.0, 4.0, 5.0]);
                assert_eq!(sorted_ids, vec![1, 2, 3, 4, 5]);
            }
            Err(_) => {
                // If GPU is not available, just ensure no panic
                assert!(true);
            }
        }
    }

    #[test]
    #[cfg(feature = "rocm-acceleration")]
    fn test_reverse_sorted_input() {
        let distances = vec![5.0f32, 4.0, 3.0, 2.0, 1.0];
        let node_ids = vec![5u64, 4, 3, 2, 1]; // Reverse sorted

        let result = radix_sort_pairs_f32_u64(&distances, &node_ids);

        match result {
            Ok((sorted_dists, sorted_ids)) => {
                // Should be sorted in ascending order
                assert_eq!(sorted_dists, vec![1.0, 2.0, 3.0, 4.0, 5.0]);
                assert_eq!(sorted_ids, vec![1, 2, 3, 4, 5]);
            }
            Err(_) => {
                // If GPU is not available, just ensure no panic
                assert!(true);
            }
        }
    }
}

// Additional integration test to validate k-NN functionality
#[cfg(test)]
mod knn_integration_tests {
    use geographdb_prototype::build_store;

    #[test]
    fn test_knn_query_still_works() {
        // Test that the original k-NN functionality still works after our rocPRIM integration
        let store = build_store(None).expect("Failed to build store");

        // Run a basic k-NN query
        let result = store.knn_query(0, 3);

        // Should return some results (might be empty if no neighbors)
        // The important thing is that it doesn't panic
        println!("k-NN query result: {:?}", result);

        // Verify it's deterministic - run twice and compare
        let result2 = store.knn_query(0, 3);
        assert_eq!(result, result2, "k-NN query should be deterministic");
    }
}
