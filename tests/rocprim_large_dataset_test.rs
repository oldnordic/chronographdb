#[cfg(test)]
#[cfg(feature = "rocm-acceleration")]
mod rocprim_large_dataset_tests {
    use geographdb_prototype::acceleration::rocprim_safe::radix_sort_pairs_f32_u64;

    #[test]
    fn test_rocprim_15k_elements() {
        // Test rocPRIM directly with 15k elements to verify GPU path works
        let n = 15_000;
        let keys: Vec<f32> = (0..n).map(|i| (n - i) as f32).collect();
        let values: Vec<u64> = (0..n).map(|i| i as u64).collect();

        println!("Testing rocPRIM with {} elements", n);

        let result = radix_sort_pairs_f32_u64(&keys, &values);
        assert!(result.is_ok(), "rocPRIM failed: {:?}", result.err());

        let (sorted_keys, sorted_values) = result.unwrap();
        assert_eq!(sorted_keys.len(), n);
        assert_eq!(sorted_values.len(), n);

        // Verify sorted correctly (ascending order)
        for i in 0..n - 1 {
            assert!(
                sorted_keys[i] <= sorted_keys[i + 1],
                "Keys not sorted at index {}: {} > {}",
                i,
                sorted_keys[i],
                sorted_keys[i + 1]
            );
        }

        // Verify first and last elements
        assert_eq!(sorted_keys[0], 1.0);
        assert_eq!(sorted_keys[n - 1], n as f32);

        println!("rocPRIM large dataset test PASSED");
    }

    #[test]
    fn test_rocprim_50k_elements() {
        // Test with even larger dataset to stress test GPU
        let n = 50_000;
        let keys: Vec<f32> = (0..n).map(|i| ((i * 7919) % n) as f32).collect(); // pseudo-random
        let values: Vec<u64> = (0..n).map(|i| i as u64).collect();

        println!("Testing rocPRIM with {} elements (pseudo-random)", n);

        let result = radix_sort_pairs_f32_u64(&keys, &values);
        assert!(result.is_ok(), "rocPRIM failed: {:?}", result.err());

        let (sorted_keys, sorted_values) = result.unwrap();
        assert_eq!(sorted_keys.len(), n);
        assert_eq!(sorted_values.len(), n);

        // Verify sorted correctly
        for i in 0..n - 1 {
            assert!(
                sorted_keys[i] <= sorted_keys[i + 1],
                "Keys not sorted at index {}: {} > {}",
                i,
                sorted_keys[i],
                sorted_keys[i + 1]
            );
        }

        println!("rocPRIM 50k dataset test PASSED");
    }

    #[test]
    fn test_rocprim_small_dataset_rejects() {
        // Test that small datasets are properly rejected
        let keys: Vec<f32> = vec![3.0, 1.0, 2.0];
        let values: Vec<u64> = vec![0, 1, 2];

        let result = radix_sort_pairs_f32_u64(&keys, &values);
        assert!(
            result.is_err(),
            "Expected error for dataset with {} elements (< 100)",
            keys.len()
        );

        // Verify error message mentions dataset size
        if let Err(e) = result {
            let err_msg = format!("{:?}", e);
            assert!(
                err_msg.contains("too small") || err_msg.contains("3 elements"),
                "Error message should mention dataset size: {}",
                err_msg
            );
        }

        println!("rocPRIM small dataset rejection test PASSED");
    }

    #[test]
    fn test_rocprim_minimum_threshold() {
        // Test exactly at the threshold (100 elements)
        let n = 100;
        let keys: Vec<f32> = (0..n).map(|i| (n - i) as f32).collect();
        let values: Vec<u64> = (0..n).map(|i| i as u64).collect();

        println!("Testing rocPRIM with minimum threshold ({} elements)", n);

        let result = radix_sort_pairs_f32_u64(&keys, &values);
        assert!(result.is_ok(), "rocPRIM should work with {} elements", n);

        let (sorted_keys, sorted_values) = result.unwrap();
        assert_eq!(sorted_keys.len(), n);

        // Verify sorted
        for i in 0..n - 1 {
            assert!(sorted_keys[i] <= sorted_keys[i + 1]);
        }

        println!("rocPRIM minimum threshold test PASSED");
    }

    #[test]
    fn test_rocprim_empty_input_handling() {
        // Test that empty input is handled gracefully
        let keys: Vec<f32> = vec![];
        let values: Vec<u64> = vec![];

        let result = radix_sort_pairs_f32_u64(&keys, &values);
        assert!(result.is_ok(), "Empty input should succeed");

        let (sorted_keys, sorted_values) = result.unwrap();
        assert_eq!(sorted_keys.len(), 0);
        assert_eq!(sorted_values.len(), 0);

        println!("rocPRIM empty input test PASSED");
    }

    #[test]
    fn test_rocprim_gpu_cpu_parity_large() {
        // Test that GPU and CPU produce identical results for large dataset
        let n = 20_000;
        let keys: Vec<f32> = (0..n).map(|i| ((i * 31) % n) as f32).collect();
        let values: Vec<u64> = (0..n).map(|i| i as u64).collect();

        // GPU sort
        let result_gpu = radix_sort_pairs_f32_u64(&keys, &values);
        assert!(result_gpu.is_ok(), "GPU sort failed");

        let (gpu_keys, gpu_values) = result_gpu.unwrap();

        // CPU sort for comparison
        let mut cpu_pairs: Vec<(f32, u64)> = keys
            .iter()
            .zip(values.iter())
            .map(|(k, v)| (*k, *v))
            .collect();
        cpu_pairs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        let (cpu_keys, cpu_values): (Vec<_>, Vec<_>) = cpu_pairs.into_iter().unzip();

        // Compare results
        assert_eq!(gpu_keys.len(), cpu_keys.len());
        assert_eq!(gpu_values.len(), cpu_values.len());

        for i in 0..n {
            assert_eq!(
                gpu_keys[i], cpu_keys[i],
                "GPU and CPU keys differ at index {}: {} vs {}",
                i, gpu_keys[i], cpu_keys[i]
            );
            assert_eq!(
                gpu_values[i], cpu_values[i],
                "GPU and CPU values differ at index {}: {} vs {}",
                i, gpu_values[i], cpu_values[i]
            );
        }

        println!("rocPRIM GPU-CPU parity test PASSED (n={})", n);
    }
}
