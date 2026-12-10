use std::collections::HashMap;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    println!("hello-std: salut din std, argumentele {:?}", args);
    let v: Vec<u64> = (1..=1000).collect();
    let mut words: HashMap<&str, usize> = HashMap::new();
    for w in "unu doi trei doi trei trei".split(' ') {
        *words.entry(w).or_default() += 1;
    }
    let mut counts: Vec<_> = words.into_iter().collect();
    counts.sort();
    println!("hello-std: Vec suma {}, HashMap {:?}", v.iter().sum::<u64>(), counts);
    let big = vec![7u8; 8 * 1024 * 1024];
    println!("hello-std: 8 MiB alocati, suma {}", big.iter().map(|&b| b as u64).sum::<u64>());
    std::process::exit(if args.len() == 3 { 0 } else { 3 });
}
