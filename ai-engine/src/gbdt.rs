//! LightGBM で学習したモデル（たくさんの小さな木の足し算）を読んで計算する。
//!
//! 外の部品に頼らないので、ブラウザ用（WebAssembly）でも動く。ファイルの形と作り方は docs/value-model.md。

use std::sync::OnceLock;

/// 分かれ道1つ。
#[derive(Clone, Copy)]
struct Node {
    /// 見る特徴量の番号。
    feature: u16,
    /// true なら、`cut` は「左へ進む番号の集まり」（ビットの並び）。false なら、`cut` は小数のしきい値。
    category: bool,
    cut: u32,
    /// 次の分かれ道。負の数は葉（`!番号`）。
    left: i32,
    right: i32,
}

/// 学習済みのモデル。
pub struct Model {
    /// 学習に使った特徴量の列の目印（`columns_hash`）。
    columns: u64,
    nodes: Vec<Node>,
    leaves: Vec<f32>,
    /// 木ごとの入口。負の数は葉。
    roots: Vec<i32>,
}

/// 埋め込んだ勝率モデル（`data/value/model.bin`）。1回だけ読む。
pub fn value_model() -> &'static Model {
    static MODEL: OnceLock<Model> = OnceLock::new();
    MODEL.get_or_init(|| {
        let m = Model::parse(crate::data::VALUE_MODEL).unwrap_or_else(|e| panic!("data/value/model.bin: {e}"));
        // デッキや特徴量を変えたのにモデルを作り直していないと、列がずれて、でたらめな勝率になる。
        assert_eq!(m.columns, columns_hash(), "特徴量の列が、勝率モデルを学習したときと違います。モデルを作り直してください（docs/value-model.md）");
        m
    })
}

/// 特徴量の列の名前とデッキの名前から作る目印（FNV-1a、64ビット）。python/value/train.py と同じ計算。
pub fn columns_hash() -> u64 {
    let names = crate::features::names().iter().chain(crate::features::deck_names());
    names.flat_map(|n| n.bytes().chain([0])).fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3))
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N], String> {
        let (head, rest) = self.0.split_first_chunk::<N>().ok_or("モデルのファイルが途中で終わっています")?;
        self.0 = rest;
        Ok(*head)
    }
}

impl Model {
    /// 書き出したモデルを読む。
    pub fn parse(bytes: &[u8]) -> Result<Model, String> {
        let mut r = Reader(bytes);
        let mut m = Model { columns: u64::from_le_bytes(r.take()?), nodes: Vec::new(), leaves: Vec::new(), roots: Vec::new() };
        for _ in 0..u32::from_le_bytes(r.take()?) {
            let n = u16::from_le_bytes(r.take()?) as usize;
            let (node0, leaf0) = (m.nodes.len() as i32, m.leaves.len() as i32);
            let link = |i: i16| if i >= 0 { node0 + i as i32 } else { !(leaf0 + !i as i32) };
            m.roots.push(if n == 0 { !leaf0 } else { node0 });
            for _ in 0..n {
                let f = u16::from_le_bytes(r.take()?);
                let cut = u32::from_le_bytes(r.take()?);
                let (left, right) = (link(i16::from_le_bytes(r.take()?)), link(i16::from_le_bytes(r.take()?)));
                m.nodes.push(Node { feature: f & 0x7FFF, category: f & 0x8000 != 0, cut, left, right });
            }
            for _ in 0..=n {
                m.leaves.push(f32::from_le_bytes(r.take()?));
            }
        }
        if !r.0.is_empty() {
            return Err("モデルのファイルの後ろに余りがあります".into());
        }
        Ok(m)
    }

    /// 勝つ確率（0〜1）。
    pub fn predict(&self, x: &[f32]) -> f32 {
        let mut sum = 0.0f64;
        for &root in &self.roots {
            let mut i = root;
            while i >= 0 {
                let n = &self.nodes[i as usize];
                let v = x[n.feature as usize];
                let left = if n.category { (0.0..32.0).contains(&v) && n.cut >> v as u32 & 1 == 1 } else { v <= f32::from_bits(n.cut) };
                i = if left { n.left } else { n.right };
            }
            sum += self.leaves[!i as usize] as f64;
        }
        (1.0 / (1.0 + (-sum).exp())) as f32
    }
}
