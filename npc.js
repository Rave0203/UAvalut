/* ================= NPCデッキの編集 =================
 * 学習とNPCが使う8つのデッキ（ai-engine/data/decks.json）を画面で入れ替える。
 * 変更はこのブラウザに下書きとして残し、「書き出し」で文字にしてClaudeに渡す
 * （サイトはリポジトリのファイルを書き換えられないため）。
 * 効果をまだDSL（ai-engine/data/cards.json と data/pools/*.json）にしていないカードは
 * NPCが動かせないので入れられない。
 * 手動モード（デッキ構築・一人回し・友人対戦）の中身には触れない。 */
(function(){
  const DATA_DIR = 'ai-engine/data/';
  const POOL_FILES = ['uma','bleach','gurren','rezero','monogatari'];   // 無いファイルは飛ばす
  const DRAFT_KEY = 'ua_npc_drafts';
  const COLOR_OF = { yellow:'黄', green:'緑', purple:'紫', red:'赤', blue:'青' };

  const npc = {
    loaded:false, error:'',
    original:{},     // デッキ名 → {カード番号: 枚数}（decks.json のまま）
    note:'',         // decks.json の note
    dsl:new Set(),   // DSLにしてあるカード番号（再録の番号も含む）
    canon:{},        // 再録の番号 → 元の番号（4枚制限を一緒に数える）
    current:'',      // いま開いているデッキ名
    drafts:{},       // デッキ名 → 下書き {カード番号: 枚数}
    showAll:false,   // 未DSLのカードも一覧に出すか
  };

  /* ---------- 画面の骨組み（見た目はデッキ構築に合わせる） ---------- */
  const css = document.createElement('style');
  css.textContent = `
#npc-list-body{max-width:680px;margin:26px auto;display:flex;flex-direction:column;gap:10px;padding:0 14px;}
#npc-list-body .lead{color:var(--dim);font-size:11px;line-height:1.8;}
.npc-chg{color:var(--note);font-size:11px;margin-right:6px;}
#npc-edit-body{display:grid;grid-template-columns:1fr 340px;height:calc(100vh - 49px);}
#npc-left{border-right:1px solid var(--line);display:flex;flex-direction:column;overflow:hidden;}
#npc-filters{display:flex;gap:8px;padding:10px;border-bottom:1px dashed var(--dim);flex-wrap:wrap;align-items:center;}
#npc-filters .hint{color:var(--dim);font-size:11px;}
#npc-grid{flex:1;overflow-y:auto;padding:12px;display:grid;grid-template-columns:repeat(auto-fill,minmax(128px,1fr));gap:14px;align-content:start;}
.gcard.off .gimg{opacity:.35;}
.gcard .nlabel{font-size:11px;text-align:center;line-height:1.4;}
.gcard .nodsl{font-size:10px;text-align:center;color:var(--dim);}
.gcard.in .gimg{border-color:var(--note);}
#npc-right{display:flex;flex-direction:column;overflow:hidden;}
#npc-head{padding:10px;border-bottom:1px dashed var(--dim);line-height:1.9;}
#npc-head b{font-size:13px;}
#npc-count{font-family:Consolas,Menlo,monospace;font-size:20px;color:var(--note);}
#npc-valid{font-size:11px;line-height:1.8;}
#npc-valid .ng{color:var(--bad);}
#npc-valid .okc{color:var(--ok);}
#npc-diff{font-size:11px;line-height:1.7;padding:8px 10px;border-bottom:1px dashed var(--dim);max-height:24vh;overflow-y:auto;}
#npc-diff .t{color:var(--note);font-size:10px;letter-spacing:.1em;}
#npc-diff .add{color:var(--ok);}
#npc-diff .del{color:var(--bad);}
#npc-deck{flex:1;overflow-y:auto;padding:10px;font-size:11px;line-height:1.6;}
#npc-foot{padding:10px;border-top:1px dashed var(--dim);display:flex;flex-direction:column;gap:6px;}
`;
  document.head.appendChild(css);

  const screens = document.createElement('div');
  screens.innerHTML = `
<div id="screen-npclist" class="screen">
  <h1>NPCデッキ <small>学習とNPCが使うデッキの入れ替え</small>
    <button class="back" onclick="showScreen('menu')">◂ メニューへ</button></h1>
  <div id="npc-list-body"></div>
</div>
<div id="screen-npcedit" class="screen">
  <h1><span id="npc-title">NPCデッキの編集</span> <small>カードを押すと1枚入る／右の−で1枚抜ける</small>
    <button class="back" onclick="openNpcDecks()">◂ NPCデッキ一覧へ</button></h1>
  <div id="npc-edit-body">
    <div id="npc-left">
      <div id="npc-filters">
        <select id="npc-f-req"><option value="">必要エナジー ▾</option>
          <option value="0">0</option><option value="1">1</option><option value="2">2</option>
          <option value="3">3</option><option value="4">4以上</option></select>
        <select id="npc-f-type"><option value="">種類 ▾</option>
          <option>キャラクター</option><option>イベント</option><option>フィールド</option></select>
        <input id="npc-f-kw" placeholder="キーワード（名前・効果・特徴）" style="width:200px">
        <button id="npc-f-all" onclick="npcToggleAll()">未DSLのカードも見る</button>
        <span class="hint">薄いカードは効果がまだDSLになっていないため入れられません</span>
      </div>
      <div id="npc-grid"></div>
    </div>
    <div id="npc-right">
      <div id="npc-head">
        <b id="npc-name"></b><br>
        <span id="npc-count">0</span> / 50
        <div id="npc-valid"></div>
      </div>
      <div id="npc-diff"></div>
      <div id="npc-deck"></div>
      <div id="npc-foot">
        <button class="warn" onclick="npcExport()">書き出し（Claudeに渡す文字を作る）</button>
        <button onclick="npcResetDeck()">このデッキを元に戻す</button>
      </div>
    </div>
  </div>
</div>`;
  while(screens.firstElementChild) document.body.appendChild(screens.firstElementChild);

  ['npc-f-req','npc-f-type'].forEach(id=>$('#'+id).addEventListener('change',renderGrid));
  $('#npc-f-kw').addEventListener('input',renderGrid);

  /* ---------- データの読み込み ---------- */
  async function getJson(path, optional){
    const r = await fetch(DATA_DIR + path, {cache:'no-cache'});
    if(!r.ok){ if(optional) return null; throw new Error(path + ' を読めませんでした（' + r.status + '）'); }
    return r.json();
  }
  function addDsl(cards){
    (cards||[]).forEach(c=>{
      npc.dsl.add(c.no);
      (c.reprints||[]).forEach(r=>{ npc.dsl.add(r); npc.canon[r] = c.no; });
    });
  }
  async function load(){
    if(npc.loaded) return;
    try{
      const decks = await getJson('decks.json');
      npc.note = decks.note || '';
      for(const [k,v] of Object.entries(decks)) if(k!=='note') npc.original[k] = v;
      addDsl((await getJson('cards.json')).cards);
      for(const f of POOL_FILES){
        const p = await getJson('pools/' + f + '.json', true).catch(()=>null);
        if(p) addDsl(p.cards);
      }
      try{ npc.drafts = JSON.parse(localStorage.getItem(DRAFT_KEY)||'{}'); }catch(e){ npc.drafts = {}; }
      // 消えたデッキの下書きは捨てる
      for(const k of Object.keys(npc.drafts)) if(!npc.original[k]) delete npc.drafts[k];
      npc.loaded = true; npc.error = '';
    }catch(e){
      npc.error = location.protocol==='file:'
        ? 'ダブルクリックで開いたときはデッキのファイルを読めません。GitHub Pages のサイトで開いてください。'
        : String(e.message || e);
    }
  }
  function saveDrafts(){ try{ localStorage.setItem(DRAFT_KEY, JSON.stringify(npc.drafts)); }catch(e){} }

  /* ---------- 呼び名とデッキの情報 ---------- */
  // レイドで出すキャラ。効果の頭の【レイド】か、レイドの条件を書いた文で見分ける
  const isRaid = c => c.type==='キャラクター' && /^【レイド】|^このカードは、[^。]*(レイドできる|レイド元に)/.test(c.eff||'');
  const reqOf = c => c.reqN || 0;          // 「黄-」は reqN 0
  function shortBase(c){ return reqOf(c) + (isRaid(c) ? 'レイド' : '') + c.name; }
  // 必要エナジー＋（レイド）＋キャラ名。同じ呼び名が並ぶときだけトリガー、それでも並べばレアリティを足す
  function labelMaker(nos){
    const cs = [...new Set(nos)].map(n=>CARDS[n]).filter(Boolean);
    const count = (f) => cs.reduce((m,c)=>(m[f(c)]=(m[f(c)]||0)+1,m),{});
    const trigName = c => c.trigK==='スペシャル'||c.trigK==='ファイナル' ? c.trigK : (c.trigK || 'トリガーなし');
    const withTrig = c => shortBase(c) + '（' + trigName(c) + '）';
    const withRar = c => withTrig(c) + c.rar;
    const b = count(shortBase), t = count(withTrig), r = count(withRar);
    // それでも並ぶときは、カード番号の下3桁を添える
    return no => {
      const c = CARDS[no]; if(!c) return no;
      if(b[shortBase(c)] <= 1) return shortBase(c);
      if(t[withTrig(c)] <= 1) return withTrig(c);
      if(r[withRar(c)] <= 1) return withRar(c);
      return withRar(c) + '［' + baseOf(no).slice(-3) + '］';
    };
  }
  const draftOf = k => npc.drafts[k] || npc.original[k];
  function deckInfo(k){
    const first = CARDS[Object.keys(npc.original[k])[0]] || {};
    const col = COLOR_OF[k.split('_')[0]] || first.color || '';
    return { work:first.work||'', color:col };
  }
  function deckTitle(k){ const i = deckInfo(k); return i.color + ' ' + i.work + '（' + k + '）'; }
  const canonOf = no => npc.canon[no] || no;
  // 4枚制限を一緒に数える単位: 再録は元の番号に寄せ、パラレル(_p1など)は外す
  const limitKey = no => baseOf(canonOf(no));
  function diffOf(k){
    const a = npc.original[k], b = draftOf(k), out = [];
    new Set([...Object.keys(a), ...Object.keys(b)]).forEach(no=>{
      const d = (b[no]||0) - (a[no]||0);
      if(d) out.push({no, d});
    });
    return out;
  }
  function problems(k){
    const deck = draftOf(k), info = deckInfo(k), out = [];
    const total = Object.values(deck).reduce((s,n)=>s+n,0);
    if(total!==50) out.push('枚数 ' + total + '/50');
    const per = {}, trig = {スペシャル:0,カラー:0,ファイナル:0};
    for(const [no,n] of Object.entries(deck)){
      const c = CARDS[no];
      if(!c){ out.push('不明なカード ' + no); continue; }
      if(c.work!==info.work) out.push(c.name + ' は別の作品');
      if(c.color!==info.color) out.push(c.name + ' は' + c.color);
      if(!npc.dsl.has(no)) out.push(c.name + ' は未DSL');
      const key = limitKey(no);
      (per[key] ||= {n:0, max:c.max, name:c.name}).n += n;
      if(trig[c.trigK]!==undefined) trig[c.trigK] += n;
    }
    for(const t of Object.values(per)) if(t.n>t.max) out.push(t.name + ' が計' + t.n + '枚（' + t.max + '枚まで）');
    for(const [t,n] of Object.entries(trig)) if(n>4) out.push(t + 'トリガーが' + n + '枚（4枚まで）');
    return {total, list:out};
  }

  /* ---------- 一覧画面 ---------- */
  window.openNpcDecks = async function(){
    showScreen('npclist');
    const body = $('#npc-list-body');
    body.innerHTML = '<p class="lead">読み込み中…</p>';
    await load();
    if(npc.error){ body.innerHTML = '<p class="lead" style="color:var(--bad)">' + esc(npc.error) + '</p>'; return; }
    const changed = Object.keys(npc.drafts).filter(k=>diffOf(k).length);
    body.innerHTML = `
      <p class="lead">学習とNPCが使うデッキです。ここで入れ替えた内容はこのブラウザに下書きとして残ります。
        学習側に届けるには、編集画面の「書き出し」で作った文字をClaudeに渡してください。</p>
      ${Object.keys(npc.original).map(k=>{
        const d = diffOf(k).length, p = problems(k);
        return `<div class="dlrow">
          <b>${esc(deckTitle(k))}</b>
          ${d ? '<span class="npc-chg">下書きあり</span>' : ''}
          <small>${p.total}枚</small>
          <button onclick="npcOpen('${k}')">編集</button>
        </div>`;
      }).join('')}
      ${changed.length ? `<button class="warn" onclick="npcExport(true)">下書きのあるデッキをまとめて書き出す（${changed.length}つ）</button>` : ''}`;
  };

  /* ---------- 編集画面 ---------- */
  window.npcOpen = function(k){
    npc.current = k;
    $('#npc-title').textContent = 'NPCデッキの編集';
    $('#npc-name').textContent = deckTitle(k);
    showScreen('npcedit');
    renderGrid(); renderDeck();
  };
  window.npcToggleAll = function(){
    npc.showAll = !npc.showAll;
    const b = $('#npc-f-all');
    b.textContent = npc.showAll ? '未DSLのカードを隠す' : '未DSLのカードも見る';
    b.classList.toggle('warn', npc.showAll);
    renderGrid();
  };
  function poolCards(k){
    const info = deckInfo(k);
    // パラレル(_p1など)は同じカードなので一覧に出さない（NPCは元の番号で持つ）
    const list = CARD_DATA.filter(c=>c.work===info.work && c.color===info.color && c.type!=='アクションポイント' && !/_p\d+$/.test(c.no));
    // 再録（UA59BT/UPD-1-074 と UA59ST/UPD-1-074 のように、弾だけが違う同じカード）は1枚にまとめる。
    // デッキに入っている番号、DSLの元の番号、DSL化済みの番号、の順に残す
    const deck = draftOf(k), pick = {};
    const rank = no => deck[no] ? 0 : (npc.canon[no]===undefined && npc.dsl.has(no)) ? 1 : npc.dsl.has(no) ? 2 : 3;
    const keyOf = no => { const c = canonOf(no); return c.slice(c.indexOf('/')+1); };
    list.forEach(c=>{ const key = keyOf(c.no); if(!pick[key] || rank(c.no) < rank(pick[key].no)) pick[key] = c; });
    const kept = new Set(Object.values(pick));
    return list.filter(c=>kept.has(c) || deck[c.no]);
  }
  function renderGrid(){
    const k = npc.current; if(!k) return;
    const req = $('#npc-f-req').value, ty = $('#npc-f-type').value, kw = $('#npc-f-kw').value.trim();
    const deck = draftOf(k);
    const all = poolCards(k);
    const label = labelMaker(all.map(c=>c.no));
    const list = all.filter(c=>{
      if(!npc.showAll && !npc.dsl.has(c.no) && !deck[c.no]) return false;
      if(req!==''){ const n=+req; if(n===4){ if(reqOf(c)<4) return false; } else if(reqOf(c)!==n) return false; }
      if(ty && c.type!==ty) return false;
      if(kw && !(c.name.includes(kw)||c.eff.includes(kw)||c.trait.includes(kw)||c.trig.includes(kw))) return false;
      return true;
    }).sort((a,b)=>reqOf(a)-reqOf(b) || a.no.localeCompare(b.no));
    if(!list.length){ $('#npc-grid').innerHTML = '<p style="color:var(--dim)">条件に合うカードがありません。</p>'; return; }
    $('#npc-grid').innerHTML = list.map(c=>{
      const n = deck[c.no]||0, ok = npc.dsl.has(c.no);
      return `<div class="gcard${ok?'':' off'}${n?' in':''}">
        ${visualHTML(c.no,'gimg').replace('class="gimg"', ok ? `class="gimg" onclick="npcChg('${c.no}',1)" title="押すと1枚入る"` : `class="gimg" onclick="cardDetail('${c.no}')"`)}
        <div class="nlabel">${esc(label(c.no))}</div>
        ${ok ? `<div class="gcount">
          <button onclick="npcChg('${c.no}',-1)">−</button>
          <span class="n">${n}</span>
          <button onclick="npcChg('${c.no}',1)">＋</button>
          <button onclick="cardDetail('${c.no}')" title="カードの詳しい内容" style="width:auto;padding:0 6px;font-size:11px">詳細</button>
        </div>` : '<div class="nodsl">未DSL（入れられません）</div>'}
      </div>`;
    }).join('');
  }
  window.npcChg = function(no, d){
    const k = npc.current, c = CARDS[no];
    if(!c || (d>0 && !npc.dsl.has(no))) return;
    const deck = {...draftOf(k)};
    const cur = deck[no]||0;
    const others = Object.entries(deck).reduce((s,[x,n])=>(x!==no && limitKey(x)===limitKey(no)) ? s+n : s, 0);
    const next = Math.min(Math.max(cur+d,0), Math.max(cur, c.max - others));
    if(d>0 && next===cur) return;          // 4枚に達している
    if(next===0) delete deck[no]; else deck[no] = next;
    // 元と同じに戻ったら下書きを消す
    const same = JSON.stringify(sortObj(deck)) === JSON.stringify(sortObj(npc.original[k]));
    if(same) delete npc.drafts[k]; else npc.drafts[k] = deck;
    saveDrafts();
    renderGrid(); renderDeck();
  };
  function sortObj(o){ return Object.keys(o).sort().reduce((m,x)=>(m[x]=o[x],m),{}); }
  function renderDeck(){
    const k = npc.current, deck = draftOf(k);
    const label = labelMaker(poolCards(k).map(c=>c.no).concat(Object.keys(deck)));
    const p = problems(k);
    $('#npc-count').textContent = p.total;
    $('#npc-valid').innerHTML = p.list.length
      ? p.list.map(t=>'<span class="ng">✗ ' + esc(t) + '</span>').join('<br>')
      : '<span class="okc">✓ 50枚・同じカード4枚まで・作品と色・DSL化済み</span>';
    const diff = diffOf(k);
    $('#npc-diff').innerHTML = diff.length
      ? '<span class="t">元のデッキとの差</span><br>' +
        diff.filter(x=>x.d>0).map(x=>`<span class="add">入れた ${esc(label(x.no))}×${x.d}</span>`).join('<br>') +
        (diff.some(x=>x.d>0) && diff.some(x=>x.d<0) ? '<br>' : '') +
        diff.filter(x=>x.d<0).map(x=>`<span class="del">抜いた ${esc(label(x.no))}×${-x.d}</span>`).join('<br>')
      : '<span class="t">元のデッキと同じです</span>';
    const rows = Object.entries(deck).map(([no,n])=>({no,n,c:CARDS[no]||{reqN:0,no}}))
      .sort((a,b)=>reqOf(a.c)-reqOf(b.c) || a.no.localeCompare(b.no));
    $('#npc-deck').innerHTML = rows.map(r=>`
      <div class="dl-row">
        <span class="x">${r.n}×</span>
        <span class="nm" onclick="cardDetail('${r.no}')">${esc(label(r.no))}</span>
        <button onclick="npcChg('${r.no}',-1)">−</button><button onclick="npcChg('${r.no}',1)">＋</button>
      </div>`).join('');
  }
  window.npcResetDeck = function(){
    const k = npc.current;
    if(!npc.drafts[k]) return;
    if(!confirm('このデッキの下書きを捨てて、元のデッキに戻しますか？')) return;
    delete npc.drafts[k]; saveDrafts();
    renderGrid(); renderDeck();
  };

  /* ---------- 書き出し ---------- */
  // Claudeがそのまま decks.json に当てられるよう、変えたデッキの全カードを番号で書く。
  // 人が読んで確かめられるよう、差を呼び名でも並べる。
  window.npcExport = function(allChanged){
    const keys = allChanged ? Object.keys(npc.drafts).filter(k=>diffOf(k).length) : [npc.current];
    const changed = keys.filter(k=>diffOf(k).length);
    if(!changed.length){ openModal('書き出し', '<p>元のデッキから変えたところがありません。</p>', [{label:'閉じる', fn:closeModal}]); return; }
    const out = { kind:'ua-npc-decks', base:'ai-engine/data/decks.json', decks:{}, changes:{} };
    const warn = [];
    for(const k of changed){
      out.decks[k] = sortObj(draftOf(k));
      const label = labelMaker(poolCards(k).map(c=>c.no).concat(Object.keys(draftOf(k))));
      out.changes[k] = diffOf(k).map(x=>(x.d>0 ? '入れた ' : '抜いた ') + label(x.no) + '×' + Math.abs(x.d));
      const p = problems(k);
      if(p.list.length) warn.push(deckTitle(k) + ': ' + p.list.join('、'));
    }
    const text = JSON.stringify(out, null, 1);
    openModal('書き出し', `
      <p style="color:var(--dim);margin-bottom:6px">下の文字を全部コピーして、Claudeとのスレッドに貼ってください。
        Claudeが確かめてから decks.json を書き換えるPRを作ります。</p>
      ${warn.length ? `<p style="color:var(--bad);margin-bottom:6px">まだ直すところがあります（このままでも書き出せます）:<br>${warn.map(esc).join('<br>')}</p>` : ''}
      <textarea id="npc-export-ta" style="width:100%;height:220px" readonly>${esc(text)}</textarea>`,
      [{label:'コピーする', fn:()=>{
        const ta = $('#npc-export-ta'); ta.select();
        const done = ()=>{ const b = document.querySelector('#modal-foot button'); if(b) b.textContent = 'コピーしました'; };
        if(navigator.clipboard) navigator.clipboard.writeText(ta.value).then(done, ()=>{ document.execCommand('copy'); done(); });
        else { document.execCommand('copy'); done(); }
      }},{label:'閉じる', fn:closeModal}]);
  };
})();
