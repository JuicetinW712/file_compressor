use std::fs::File;
use std::io::{self, Read, BufWriter, BufReader};
use std::path::Path;
use std::thread::{self, available_parallelism};

use crate::bitwriter::BitWriter;
use crate::fileops;
use crate::map::{ByteMap, CountMap};
use crate::heap::Heap;
use crate::node::Node;

use concat_strs::concat_strs;
use itertools::Itertools;

const BYTES_MULTIPLIER: usize = 80_000;
const READER_CAPACITY: usize = 10_485_760;      // Probably can't fit in stack

pub struct Huffman;

impl Huffman {
    // Builds a huffman tree from a heap of nodes
    fn build_tree(heap: &mut Heap<Node>) -> Node {
        let size = heap.size();

        for _ in 1..size {
            let left = heap.remove().unwrap();
            let right = heap.remove().unwrap();
            let freq = left.get_freq() + right.get_freq();

            let node = Node::new_huffman(left, right, freq);
            heap.insert(node);
        }

        heap.remove().unwrap()
    }

    /// Writes the huffman codes of the file at `file_path` to a new file at `new_path`,
    /// padding the last byte with zeros
    ///
    /// Only the codes are written, not the table needed to decode them
    pub fn encode(file_path: &Path, new_path: &Path) -> io::Result<()> {
        let file = File::open(file_path)?;
        let mut heap = Huffman::create_node_heap(file_path)?;
        let new_file = fileops::create_file(new_path)?;

        // An empty file has no tree to build and nothing to encode
        if heap.size() == 0 {
            return Ok(());
        }

        let root = Huffman::build_tree(&mut heap);
        let table = Self::generate_codes(&root);

        let mut writer = BitWriter::new(BufWriter::new(new_file));
        for byte in BufReader::new(file).bytes() {
            if let Some(code) = table.get(byte?) {
                for bit in code.chars() {
                    writer.write_bit(bit == '1')?;
                }
            }
        }

        writer.flush()
    }

    // Generate huffman codes recursively from a huffman tree
    fn generate_codes(root: &Node) -> ByteMap<String> {
        let mut map = ByteMap::new();
        if let Some(byte) = root.get_byte() {
            // A lone leaf has an empty path, but still needs a one bit code
            map.insert("0".to_string(), byte);
        } else {
            Self::gen_codes_helper(&mut map, Some(root), "");
        }
        map
    }

    // Helper for generating huffman codes from a huffman tree
    fn gen_codes_helper(table: &mut ByteMap<String>, curr_node: Option<&Node>, curr_code: &str) {
        if let Some(node) = curr_node {
            if node.get_left() == None && node.get_right() == None {
                table.insert(curr_code.to_string(), node.get_byte().unwrap());
            } else {
                Self::gen_codes_helper(table, node.get_left(), &concat_strs!(curr_code, '0'));
                Self::gen_codes_helper(table, node.get_right(), &concat_strs!(curr_code, '1'));
            }
        }
    }

    // Does the same thing as generate_codes but uses a stack instead of recursion
    // to prevent stack overflow
    fn gen_codes_safe(root: &Node) -> ByteMap<String> {
        let mut stack = Vec::with_capacity(256);
        let mut table = ByteMap::new();
        // A lone leaf has an empty path, but still needs a one bit code
        let root_code = if root.get_byte().is_some() { "0" } else { "" };
        stack.push((root, root_code.to_string()));

        while let Some((node, code)) = stack.pop() {
            let code: &str = code.as_ref();
            if node.get_left() == None && node.get_right() == None {
                table.insert(code.to_string(), node.get_byte().unwrap());
            } else {
                if let Some(left_node) = node.get_left() {
                    stack.push((left_node, concat_strs!(code, '0')));
                } 
                if let Some(right_node) = node.get_right() {
                    stack.push((right_node, concat_strs!(code, '1')));
                }
            }
        }
        table
    }

    // Creates a heap of nodes from a file
    fn create_node_heap(file_path: &Path) -> io::Result<Heap<Node>> {
        let file = File::open(file_path)?;
        let char_count = Self::create_freq_table(&file)?;

        let mut node_vec: Vec<Node> = Vec::with_capacity(256);
        for (byte, count) in char_count.iter() {
            node_vec.push(Node::new(byte, count));
        }
        Ok(Heap::new(node_vec))
    } 

    pub fn create_freq_table(file: &File) -> io::Result<CountMap> {
        let worker_count = available_parallelism().unwrap().get();
        let bytes_each = worker_count * BYTES_MULTIPLIER;

        let reader = io::BufReader::with_capacity(READER_CAPACITY, file);
        let mut result = CountMap::new();

        for page in &reader.bytes().chunks(bytes_each) {
            let data = page.collect::<io::Result<Vec<u8>>>()?;

            match data.len() {
                0 => (),
                l if l < 320_000 => count_single_thread(&mut result, data),
                _ => count_multi_thread(&mut result, data, worker_count)
            }
        }

        Ok(result)
    }

}

#[inline]
fn count_single_thread(result: &mut CountMap, data: Vec<u8>) {
    for byte in data {
        result.increment_count(byte);
    }
}

#[inline]
fn count_multi_thread(result: &mut CountMap, data: Vec<u8>, threads: usize) {
    thread::scope(|s| {
        let mut handles = Vec::with_capacity(threads);
        for chunk in data.chunks(data.len()/ threads + 1) {
            handles.push(s.spawn( || count(chunk)));
        }
        for handle in handles {
            let map = handle.join().unwrap();
            for (key, value) in map.iter() {
                result.increment_count_by(key, value);
            }
        }
    })
}

#[inline]
fn count(input: &[u8]) -> CountMap {
    let mut map = CountMap::new();
    for byte in input {
        map.increment_count(*byte);
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bitreader::BitReader;
    use crate::tests::TempDir;
    use std::fs;

    // Encodes the data, then decodes it by walking the same tree
    fn assert_round_trip(name: &str, data: &[u8]) {
        let dir = TempDir::new(name);
        let (input, output) = (dir.path("in"), dir.path("out"));
        fs::write(&input, data).unwrap();
        Huffman::encode(&input, &output).unwrap();
        let encoded = fs::read(&output).unwrap();

        if data.is_empty() {
            assert!(encoded.is_empty());
            return;
        }

        let root = Huffman::build_tree(&mut Huffman::create_node_heap(&input).unwrap());
        let mut reader = BitReader::new(&encoded[..]);
        let mut decoded = Vec::new();
        while decoded.len() < data.len() {
            let mut node = &root;
            loop {
                let bit = reader.read_bit().unwrap();
                node = match bit {
                    0 => node.get_left().unwrap_or(node),
                    _ => node.get_right().unwrap(),
                };
                if let Some(byte) = node.get_byte() {
                    decoded.push(byte);
                    break;
                }
            }
        }
        assert!(decoded == data);

        let (codes, safe_codes) = (Huffman::generate_codes(&root), Huffman::gen_codes_safe(&root));
        assert_eq!(codes.get_copy(), safe_codes.get_copy());
    }

    #[test]
    fn round_trips() {
        assert_round_trip("huffman_empty", b"");
        assert_round_trip("huffman_single", b"aaaaaaaaaaa");
        assert_round_trip("huffman_text", include_bytes!("../green.txt"));
        let all_bytes: Vec<u8> = (0..=255).cycle().take(1000).collect();
        assert_round_trip("huffman_all_bytes", &all_bytes);
    }

    #[test]
    fn multi_threaded_count_matches() {
        let data: Vec<u8> = (0..1_000_000u32).map(|i| (i % 251) as u8).collect();
        let mut result = CountMap::new();
        count_multi_thread(&mut result, data.clone(), 4);
        assert_eq!(result.get_copy(), count(&data).get_copy());
    }
}
