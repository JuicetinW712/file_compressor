pub struct Heap<T: PartialOrd> {
    items: Vec<T>,
}

impl<T: PartialOrd> Heap<T> {
    /// Instantiates a new `Heap`
    pub fn new(items: Vec<T>) -> Self {
        let mut heap = Self {items};
        heap.heapify();
        heap
    }

    fn heapify(&mut self) {
        for i in (0..self.size() / 2).rev() {
            self.sift_down(i)
        }
    }

    /// Insert an item into the heap
    pub fn insert(&mut self, item: T) {
        self.items.push(item);
        self.sift_up()
    }

    /// Remove an item from the heap
    pub fn remove(&mut self) -> Option<T> {
        match self.size() {
            0 => None,
            1 => self.items.pop(),
            _ => {
                let item = self.items.swap_remove(0);
                self.sift_down(0);
                Some(item)
            }
        }
     }

    // Sifts an item down the heap until the priority is correct
    fn sift_down(&mut self, mut pos: usize) {
        while pos < self.size() / 2 {
            let left = 2 * pos + 1;
            let right = left + 1;
            let mut largest = pos;

            if self.items[left] > self.items[largest] {
                largest = left;
            }

            if right < self.size() && self.items[right] > self.items[largest] {
                largest = right;
            }

            if largest == pos {
                return;
            }

            self.items.swap(pos, largest);
            pos = largest;
        }
    }

    // Sifts an item up the heap until the priority is correct
    fn sift_up(&mut self) {
        let mut pos = self.size() - 1;
        while pos > 0 {
            let parent = (pos - 1) / 2;
            if self.items[pos] <= self.items[parent] {
                return;
            }
            self.items.swap(pos, parent);
            pos = parent;
        }
    }

    /// Returns the size of the heap
    pub fn size(&self) -> usize {
        self.items.len()
    }
 }

 #[test]
 fn test_1() {
    let mut heap = Heap::new(vec![4,7,2,3,4]);
    assert_eq!(heap.remove(), Some(7));
    assert_eq!(heap.remove(), Some(4));
    assert_eq!(heap.remove(), Some(4));
    assert_eq!(heap.remove(), Some(3));
    assert_eq!(heap.remove(), Some(2));
 }

 #[test]
 fn test_single_item() {
    let mut heap = Heap::new(vec![1]);
    assert_eq!(heap.remove(), Some(1));
    assert_eq!(heap.remove(), None);
 }

 #[test]
 fn test_empty() {
    let mut heap: Heap<i32> = Heap::new(vec![]);
    assert_eq!(heap.remove(), None);
 }

 

#[cfg(test)]
mod more_tests {
    use super::Heap;

    fn random_values(len: usize, state: &mut u64) -> Vec<i64> {
        (0..len).map(|_| {
            *state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (*state >> 33) as i64 % 100
        }).collect()
    }

    #[test]
    fn heapify_pops_in_descending_order() {
        let mut state = 7;
        for len in 0..200 {
            let items = random_values(len, &mut state);
            let mut expected = items.clone();
            expected.sort_unstable_by(|a, b| b.cmp(a));

            let mut heap = Heap::new(items);
            for value in expected {
                assert_eq!(heap.remove(), Some(value), "len {len}");
            }
            assert_eq!(heap.remove(), None);
        }
    }

    #[test]
    fn insert_pops_in_descending_order() {
        let mut state = 11;
        let items = random_values(300, &mut state);
        let mut expected = items.clone();
        expected.sort_unstable_by(|a, b| b.cmp(a));

        let mut heap = Heap::new(Vec::new());
        for item in items {
            heap.insert(item);
        }
        assert_eq!(heap.size(), 300);
        for value in expected {
            assert_eq!(heap.remove(), Some(value));
        }
    }
}
