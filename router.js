/* ================= 画面ごとのURL =================
 * 画面を切り替えるたびに URL を変える（メニュー /UAvalut/、デッキ一覧 /UAvalut/decks、
 * デッキ構築 /UAvalut/deck、対戦 /UAvalut/battle、NPCデッキ /UAvalut/npc）。ブラウザの「戻る」「進む」で画面が戻る。
 * index.html の showScreen を包むだけで、画面の中身は変えない。
 * GitHub Pages で /UAvalut/deck を直接開くと 404.html が出るので、404.html が
 * /UAvalut/?route=deck に読み直させ、ここで元の URL と画面に戻す。
 * ダブルクリックで開いたとき（file://）は URL を変えない。 */
(function(){
  if(location.protocol === 'file:') return;

  const PATH_OF = { menu:'', decklist:'decks', builder:'deck', battle:'battle', npclist:'npc', npcedit:'npc' };   // 画面 → URL の最後
  const SCREEN_OF = { '':'menu', 'index.html':'menu', decks:'decklist', deck:'builder', battle:'battle', npc:'npclist' };
  const base = location.pathname.slice(0, location.pathname.lastIndexOf('/') + 1);   // 例: /UAvalut/
  let current = 'menu';     // いま出している画面
  let quiet = false;        // 「戻る」「進む」で切り替えている最中は、履歴に足さない

  const inner = showScreen;
  showScreen = function(name){
    inner(name);
    current = name;
    if(quiet) return;
    const url = base + PATH_OF[name];
    if(location.pathname !== url) history.pushState(null, '', url);
  };
  // 履歴に足さずに画面を切り替える
  function switchQuietly(fn){ quiet = true; try{ fn(); } finally{ quiet = false; } }
  // 画面を開く。NPCデッキの一覧はデッキのファイルを読むので、npc.js の openNpcDecks で開く
  function open(name){ if(name === 'npclist' && window.openNpcDecks) openNpcDecks(); else showScreen(name); }

  window.addEventListener('popstate', () => {
    const target = SCREEN_OF[location.pathname.slice(base.length)] || 'menu';
    if(NET && current !== 'battle'){
      // 友人対戦の相手を待っている最中は、待機の小窓の「中止してメニューへ」と同じ確認を出す
      if(!confirm('接続を中止してメニューに戻りますか？')){ history.pushState(null, '', base + PATH_OF[current]); return; }
      switchQuietly(() => leaveBattle(true));
    }
    if(current !== 'battle') closeModal();   // デッキの確認や対戦の準備の小窓は、画面と一緒に閉じる
    if(current === 'battle' && target !== 'battle'){
      // 対戦中の「戻る」は、「メニューへ」ボタンと同じ確認を出す
      switchQuietly(() => leaveBattle());
      if(current === 'battle'){ history.pushState(null, '', base + PATH_OF.battle); return; }   // やめたときは対戦に残る
    }
    if(target === 'battle' && current !== 'battle'){
      // 終わった対戦には戻れない（手動モードは盤面を保存していない）
      history.replaceState(null, '', base);
      switchQuietly(() => showScreen('menu'));
      return;
    }
    switchQuietly(() => open(target));
  });

  // 開いたときの画面。404.html から来たときは ?route= に元の URL の最後が入っている
  const route = new URLSearchParams(location.search).get('route');
  const path = route !== null ? route : location.pathname.slice(base.length);
  let first = SCREEN_OF[path] || 'menu';
  if(first === 'battle') first = 'menu';   // 読み込み直したときも、対戦はメニューへ戻す
  history.replaceState(null, '', base + PATH_OF[first] + location.hash);
  if(first !== 'menu') switchQuietly(() => open(first));
})();
