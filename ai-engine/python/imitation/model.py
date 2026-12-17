"""模倣学習のモデル。観測から、選べる行動それぞれの点数と、勝てる見込みを出す。

形の考え方（docs/observation.md の観測をそのまま使う）:
- 見えるカード1枚を1つのトークンにし、盤面全体の数字（globals）も1つのトークンにして、Transformer に通す。
  カードの枚数は場面ごとに違うが、Transformer は何枚でも同じように扱える。
- 行動は、種類と数字に加えて、指しているカードのトークン（Transformer を通したあとのもの）を足して表す。
  「どのカードを出すか」を、カードの中身を見て比べられるようにするため。
- 選べる行動の点数を比べて、NPC が選んだ行動を当てるように学ぶ（クロスエントロピー）。
- あわせて、その場面から勝ったかどうかも当てる（勝てる見込み。手順4の強化学習と先読みで使う）。
"""

import torch
from torch import nn

# tokens の列（docs/observation.md）
KIND, OWNER, ZONE, POS, RESTED, FROZEN, BP, BP0, REQ, AP, GEN, CTYPE, RAID, RAIDED, COLOR, ROLE = range(16)
NUMERIC = [OWNER, POS, RESTED, FROZEN, BP, BP0, REQ, AP, GEN, RAID, RAIDED]
N_ZONES = 11
N_ROLES = 5
N_CTYPES = 4
N_COLORS = 5
# actions の列
A_TYPE, A_CARD, A_ONTO, A_LINE, A_NUM, A_LIFE = range(6)
N_ACTION_TYPES = 25
# globals の43番は「このターンに最後に手札から使ったカードの種類（番号+1、なければ0）」。
# 数としてではなく、カードの種類として扱う（kind の埋め込みの番号と同じ並び）。
G_LAST_USED = 43


class Net(nn.Module):
    def __init__(self, n_kinds, global_dim, d=128, layers=3, heads=4):
        super().__init__()
        self.n_kinds = n_kinds
        # 相手の裏向きのカード（種類 -1）を 0 番にするため、種類の番号は +1 して使う。
        self.kind = nn.Embedding(n_kinds + 1, d)
        self.zone = nn.Embedding(N_ZONES, d)
        self.role = nn.Embedding(N_ROLES, d)
        self.ctype = nn.Embedding(N_CTYPES, d)
        self.color = nn.Embedding(N_COLORS, d)
        self.num = nn.Linear(len(NUMERIC), d)
        self.glob = nn.Linear(global_dim, d)
        layer = nn.TransformerEncoderLayer(d, heads, dim_feedforward=4 * d, dropout=0.0, batch_first=True, norm_first=True)
        self.encoder = nn.TransformerEncoder(layer, layers, enable_nested_tensor=False)
        self.norm = nn.LayerNorm(d)
        # 行動
        self.a_type = nn.Embedding(N_ACTION_TYPES, d)
        self.a_line = nn.Embedding(3, d)  # -1, 0, 1
        self.a_num = nn.Embedding(17, d)  # 0〜15、それ以上は16
        self.a_life = nn.Embedding(12, d)  # -1, 0〜9、それ以上は10
        self.no_card = nn.Parameter(torch.zeros(d))
        self.card_proj = nn.Linear(d, d)
        self.onto_proj = nn.Linear(d, d)
        self.a_mlp = nn.Sequential(nn.Linear(2 * d, d), nn.GELU(), nn.Linear(d, 1))
        self.v_mlp = nn.Sequential(nn.Linear(d, d), nn.GELU(), nn.Linear(d, 1))

    def encode(self, gl, tok, tok_mask):
        t = tok
        kind = (t[..., KIND].long() + 1).clamp(0, self.n_kinds)
        x = (
            self.kind(kind)
            + self.zone(t[..., ZONE].long().clamp(0, N_ZONES - 1))
            + self.role(t[..., ROLE].long().clamp(0, N_ROLES - 1))
            + self.ctype(t[..., CTYPE].long().clamp(0, N_CTYPES - 1))
            + self.color(t[..., COLOR].long().clamp(0, N_COLORS - 1))
            + self.num(self._numeric(t))
        )
        last = gl[:, G_LAST_USED].long().clamp(0, self.n_kinds)
        gl = gl.clone()
        gl[:, G_LAST_USED] = 0.0
        g = (self.glob(gl) + self.kind(last)).unsqueeze(1)
        h = torch.cat([g, x], dim=1)
        pad = torch.cat([torch.zeros_like(tok_mask[:, :1]), ~tok_mask], dim=1)  # True が埋めた行
        h = self.norm(self.encoder(h, src_key_padding_mask=pad))
        return h[:, 0], h[:, 1:]

    @staticmethod
    def _numeric(t):
        x = t[..., NUMERIC].clone()
        x[..., NUMERIC.index(POS)] = x[..., NUMERIC.index(POS)] / 10.0
        return x

    def _pick(self, cards, idx):
        """行動が指すトークンの表現。指していない（-1）なら `no_card`。"""
        b, n, d = cards.shape
        safe = idx.clamp(0, max(n - 1, 0))
        got = torch.gather(cards, 1, safe.unsqueeze(-1).expand(-1, -1, d))
        none = self.no_card.expand_as(got)
        return torch.where((idx >= 0).unsqueeze(-1), got, none)

    def forward(self, gl, tok, tok_mask, act, act_mask):
        """戻り値: (行動の点数 (b, 行動数)、選べない行は -inf, 勝てる見込みのロジット (b,))"""
        ctx, cards = self.encode(gl, tok, tok_mask)
        a = act.clamp(min=-1)
        e = (
            self.a_type(a[..., A_TYPE].clamp(0, N_ACTION_TYPES - 1))
            + self.a_line(a[..., A_LINE] + 1)
            + self.a_num(a[..., A_NUM].clamp(0, 16))
            + self.a_life((a[..., A_LIFE] + 1).clamp(0, 11))
            + self.card_proj(self._pick(cards, a[..., A_CARD]))
            + self.onto_proj(self._pick(cards, a[..., A_ONTO]))
        )
        h = torch.cat([e, ctx.unsqueeze(1).expand_as(e)], dim=-1)
        logits = self.a_mlp(h).squeeze(-1)
        logits = logits.masked_fill(~act_mask, float("-inf"))
        value = self.v_mlp(ctx).squeeze(-1)
        return logits, value


def to_tensors(batch, device):
    gl, tok, tok_mask, act, act_mask, label, won = batch
    f = lambda x: torch.from_numpy(x).to(device)
    return f(gl), f(tok), f(tok_mask), f(act), f(act_mask), f(label), f(won)
