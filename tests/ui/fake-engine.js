// 화면 시험용 가짜 Tauri 엔진(브라우저 안에서 동작). 실제 엔진의 API.md 규격을 따라 메모리에서만 흉내 낸다.
(() => {
  const F = window.__fake = {
    calls: [], docs: new Map(), nextDoc: 1, nextPage: 1, nextOv: 1, nextImg: 1, nextCand: 1, nextVault: 1,
    pickOpen: ['/t/계약서.pdf'], pickSave: null, repoSet: true,
    settings: { checkUpdatesOnStart: false, theme: 'system', viewMode: 'continuous', defaultDpi: 200, ocr: { engine: 'windows', localBaseUrl: 'http://localhost:11434', localModel: '', claudeModel: 'claude-sonnet-5-5' }, recentFiles: [] },
    update: { available: false, currentVersion: '1.0.0' }, updateDownloaded: false, installed: false,
    vault: [], images: {}, results: new Map(), plans: new Map(), handlers: {}, cands: new Map(),
    ocrEngines: [{ engine: 'windows', available: true, external: false }, { engine: 'local_http', available: true, external: false }, { engine: 'claude', available: true, external: true }, { engine: 'codex', available: false, external: true, reason: 'PATH에서 codex를 찾지 못했습니다' }],
    delay: 0,
  };
  const clone = o => JSON.parse(JSON.stringify(o));
  const err = (code, message, detail) => Promise.reject({ code, message, detail });
  const D = id => { const d = F.docs.get(id); if (!d) throw { code: 'NO_SUCH_DOC', message: '문서를 찾을 수 없습니다' }; return d; };
  const state = d => ({ id: d.id, name: d.name, path: d.path, pages: clone(d.pages).map(p => ({ ...p, hasMask: p.overlays.some(o => o.type === 'mask') })), rev: d.rev, canUndo: d.undo.length > 0, canRedo: d.redo.length > 0, dirty: d.dirty, encrypted: d.encrypted });
  const mkPage = (w = 595, h = 842, extra = {}) => ({ id: F.nextPage++, src: { kind: 'blank', wPt: w, hPt: h }, rot: 0, deleted: false, crop: null, adjust: null, overlays: [], wPt: w, hPt: h, ...extra });
  const base = p => String(p).split(/[\\/]/).pop();
  function newDoc(name, path, n, o = {}) {
    const d = { id: F.nextDoc++, name, path, pages: [], rev: 0, undo: [], redo: [], dirty: false, encrypted: false, scan: !!o.scan, ...o };
    for (let i = 0; i < n; i++) d.pages.push(mkPage(595, 842, { src: { kind: 'source', source: d.id, page: i } }));
    F.docs.set(d.id, d); return d;
  }
  const snap = d => { d.undo.push(clone(d.pages)); d.redo = []; d.dirty = true; d.rev++; };
  const vis = d => d.pages.filter(p => !p.deleted);
  const find = (d, id) => { const p = d.pages.find(p => p.id === id); if (!p) throw { code: 'NO_SUCH_PAGE', message: '쪽을 찾을 수 없습니다' }; return p; };
  const wordsOf = (d, i) => d.scan ? [] : [
    { t: '계약서', rect: { x: .1, y: .1, w: .2, h: .03 } }, { t: '홍길동', rect: { x: .1, y: .2, w: .15, h: .03 } },
    ...(i === 0 ? [{ t: '900101-1234567', rect: { x: .1, y: .3, w: .3, h: .03 } }, { t: '010-1234-5678', rect: { x: .1, y: .4, w: .25, h: .03 } }] : []),
    ...(i === 1 ? [{ t: '010-9999-0000', rect: { x: .1, y: .4, w: .25, h: .03 } }] : []),
  ];
  const emit = (n, p) => (F.handlers[n] || []).forEach(h => h({ payload: p }));
  F.emit = emit;
  const cands = (d, kinds, words) => {
    const out = [], pagesWithoutText = [];
    vis(d).forEach((p, i) => {
      if (d.scan) { pagesWithoutText.push(p.id); return; }
      for (const w of wordsOf(d, i)) {
        const kind = /^\d{6}-\d{7}$/.test(w.t) ? 'rrn' : /^010-/.test(w.t) ? 'phone' : null;
        if (words ? words.some(x => w.t.includes(x)) : kind && kinds.includes(kind)) out.push({ id: F.nextCand++, pageId: p.id, kind: words ? 'word' : kind, preview: w.t, rects: [w.rect] });
      }
    });
    return { candidates: out, pagesWithoutText };
  };
  const insertAt = (d, before, ps) => { const i = before == null ? d.pages.length : d.pages.findIndex(p => p.id === before); d.pages.splice(i < 0 ? d.pages.length : i, 0, ...ps); };

  const H = {
    table_image: () => 'data:image/svg+xml;utf8,' + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="595" height="842"><rect width="100%" height="100%" fill="#fff"/><rect x="60" y="80" width="470" height="120" fill="none" stroke="#000"/><text x="70" y="110">Item</text><text x="300" y="110">Amount</text></svg>'),
    table_extract: a => a.pageIds.map(() => { const c = [a.region.x, ...(a.cols || [a.region.x + a.region.w / 2]), a.region.x + a.region.w]; const cells = []; for (let r = 0; r < 2; r++) for (let k = 0; k < c.length - 1; k++) cells.push({ r, c: k, rs: 1, cs: 1, text: `칸${r}-${k}` }); return { cols: c, nRows: 2, cells, ruled: true }; }),
    pages_deskew: a => ({ doc: H.get_document(a), fixed: a.pageIds.length, straight: 0, skipped: 0 }), table_save: () => null, office_to_pdf: () => null, doc_to_docx: () => null, doc_to_pptx: () => 3,
    pick_open_files: () => clone(F.pickOpen), pick_save_path: a => F.pickSave === null ? '/out/' + a.suggestedName : F.pickSave, pick_folder: () => '/out',
    take_launch_paths: () => F.launch || [], uptime_ms: () => (F.uptimes && F.uptimes.shift()) || 0, settings_get: () => clone(F.settings), settings_set: a => { F.settings = clone(a.settings); return clone(F.settings); },
    self_check: () => (F.selfCheckBad
      ? [{ name: '앱 실행 파일', ok: true, detail: 'C:\\Users\\t\\AppData\\Local\\모두의 PDF\\modupdf.exe' }, { name: '복구 도구(qpdf) 실행', ok: false, detail: '액세스가 거부되었습니다 (os error 5)' }, { name: '업데이트용 · GitHub 직접 연결(443)', ok: false, detail: '실패 (140.82.0.1:443: timed out)' }]
      : [{ name: '앱 실행 파일', ok: true, detail: 'C:\\app\\modupdf.exe' }, { name: 'PDF 엔진(pdfium) 불러오기', ok: true, detail: 'pdfium.dll' }]),
    app_info: () => ({ version: '1.0.0', os: 'test', pdfium: 'x', qpdf: 'x', repo: F.repoSet ? 'o/r' : 'OWNER/REPO', exe: 'C:\\Users\\t\\AppData\\Local\\모두의 PDF\\modupdf.exe', edition: F.lite ? 'lite' : 'standard' }),
    allow_recent: () => {},
    open_documents: a => {
      const opened = [], failed = [];
      for (const path of a.paths) {
        const name = base(path);
        if (/pw/.test(name) && (a.passwords || {})[path] !== '1234') { failed.push({ path, code: (a.passwords || {})[path] ? 'PASSWORD_WRONG' : 'PASSWORD_REQUIRED', message: '암호가 필요합니다' }); continue; }
        if (/sealed/.test(name)) { failed.push({ path, code: 'NOT_PDF', message: '이 파일은 PDF 형식으로 읽을 수 없습니다. 문서 보안으로 암호화된 파일일 수 있습니다.', detail: '파일 크기 4096 바이트 · 맨 앞 16바이트 3c 46 41 53 4f 4f · 앞쪽 문자열 "<FASOO SECURE>"' }); continue; }
        if (/blocked/.test(name)) { failed.push({ path, code: 'QPDF_BLOCKED', message: '복구 도구(qpdf.exe)를 실행하지 못했습니다.', detail: 'qpdf 실행 오류: 액세스가 거부되었습니다 (os error 5)' }); continue; }
        if (/missing/.test(name)) { failed.push({ path, code: 'FILE_NOT_FOUND', message: '파일을 찾을 수 없습니다' }); continue; }
        const n = /big/.test(name) ? 150 : /scan/.test(name) ? 2 : 3;
        const d = newDoc(name, path, n, { scan: /scan/.test(name), encrypted: /pw/.test(name) });
        opened.push(state(d));
        F.settings.recentFiles = [path, ...F.settings.recentFiles.filter(x => x !== path)].slice(0, 10);
      }
      return { opened, failed };
    },
    get_document: a => state(D(a.docId)), close_document: a => { F.docs.delete(a.docId); }, list_documents: () => [...F.docs.values()].map(d => ({ id: d.id, name: d.name, pageCount: vis(d).length, dirty: d.dirty, rev: d.rev })),
    pages_set_deleted: a => { const d = D(a.docId); snap(d); a.pageIds.forEach(i => { find(d, i).deleted = a.deleted; }); return state(d); },
    pages_rotate: a => { const d = D(a.docId); snap(d); a.pageIds.forEach(i => { const p = find(d, i); p.rot = ((p.rot + a.delta) % 360 + 360) % 360; }); return state(d); },
    pages_move: a => { const d = D(a.docId); snap(d); const set = new Set(a.pageIds), mv = d.pages.filter(p => set.has(p.id)), rest = d.pages.filter(p => !set.has(p.id)); const i = a.beforePageId == null ? rest.length : rest.findIndex(p => p.id === a.beforePageId); rest.splice(i, 0, ...mv); d.pages = rest; return state(d); },
    pages_duplicate: a => { const d = D(a.docId); snap(d); const ids = []; const out = []; for (const p of d.pages) { out.push(p); if (a.pageIds.includes(p.id)) { const c = clone(p); c.id = F.nextPage++; c.overlays.forEach(o => { o.id = F.nextOv++; }); out.push(c); ids.push(c.id); } } d.pages = out; return { ...state(d), doc: state(d), newPageIds: ids }; },
    pages_reverse: a => { const d = D(a.docId); snap(d); const v = vis(d).reverse(); let k = 0; d.pages = d.pages.map(p => p.deleted ? p : v[k++]); return state(d); },
    pages_insert_blank: a => { const d = D(a.docId); snap(d); const ps = Array.from({ length: a.count || 1 }, () => mkPage()); insertAt(d, a.beforePageId, ps); return { ...state(d), doc: state(d), newPageIds: ps.map(p => p.id) }; },
    pages_insert_from_doc: a => { const d = D(a.docId), s = D(a.fromDocId); snap(d); const ps = vis(s).map(p => ({ ...clone(p), id: F.nextPage++ })); insertAt(d, a.beforePageId, ps); return { ...state(d), doc: state(d), newPageIds: ps.map(p => p.id) }; },
    pages_copy: a => { const s = D(a.docId); F.clip = clone(vis(s).filter(p => a.pageIds.includes(p.id))); return { count: F.clip.length, shared: false }; },
    pages_paste: a => { const d = D(a.docId); if (!F.clip) throw { code: 'CLIPBOARD_EMPTY', message: '붙여 넣을 쪽이 없습니다' }; snap(d); const ps = F.clip.map(p => ({ ...clone(p), id: F.nextPage++ })); insertAt(d, a.beforePageId, ps); return { ...state(d), doc: state(d), newPageIds: ps.map(p => p.id), failed: [] }; },
    pages_insert_files: a => { const d = D(a.docId); snap(d); const ps = a.paths.flatMap(() => [mkPage(), mkPage()]); insertAt(d, a.beforePageId, ps); return { ...state(d), doc: state(d), newPageIds: ps.map(p => p.id), failed: [] }; },
    pages_crop: a => { const d = D(a.docId); snap(d); a.pageIds.forEach(i => { find(d, i).crop = a.crop; }); return state(d); },
    pages_adjust: a => { const d = D(a.docId); snap(d); a.pageIds.forEach(i => { find(d, i).adjust = a.adjust; }); return state(d); },
    undo: a => { const d = D(a.docId); if (!d.undo.length) throw { code: 'INVALID_ARG', message: '되돌릴 작업이 없습니다' }; d.redo.push(clone(d.pages)); d.pages = d.undo.pop(); d.rev++; d.dirty = d.undo.length > 0; return state(d); },
    redo: a => { const d = D(a.docId); if (!d.redo.length) throw { code: 'INVALID_ARG', message: '다시 실행할 작업이 없습니다' }; d.undo.push(clone(d.pages)); d.pages = d.redo.pop(); d.rev++; d.dirty = true; return state(d); },
    documents_merge: a => { const n = newDoc(a.name, null, 0); n.pages = a.docIds.flatMap(i => vis(D(i)).map(p => ({ ...clone(p), id: F.nextPage++ }))); if (a.interleave) { const A = vis(D(a.docIds[0])), B = vis(D(a.docIds[1])); if (a.reverseSecond) B.reverse(); n.pages = []; for (let i = 0; i < Math.max(A.length, B.length); i++) { if (A[i]) n.pages.push({ ...clone(A[i]), id: F.nextPage++ }); if (B[i]) n.pages.push({ ...clone(B[i]), id: F.nextPage++ }); } } n.dirty = true; return state(n); },
    overlay_add: a => { const d = D(a.docId), p = find(d, a.pageId); snap(d); const o = { ...clone(a.overlay), id: F.nextOv++ }; p.overlays.push(o); return clone(o); },
    overlay_update: a => { const d = D(a.docId), p = find(d, a.pageId); snap(d); const i = p.overlays.findIndex(o => o.id === a.overlay.id); if (i < 0) throw { code: 'NO_SUCH_OVERLAY', message: '없음' }; p.overlays[i] = clone(a.overlay); return clone(a.overlay); },
    overlay_remove: a => { const d = D(a.docId), p = find(d, a.pageId); snap(d); p.overlays = p.overlays.filter(o => o.id !== a.overlayId); },
    overlay_clear: a => { const d = D(a.docId), p = find(d, a.pageId); const n = p.overlays.filter(o => !a.onlyMasks || o.type === 'mask').length; if (!n) throw { code: 'NO_SUCH_OVERLAY', message: '없음' }; snap(d); p.overlays = p.overlays.filter(o => a.onlyMasks && o.type !== 'mask'); return n; },
    overlay_repeat: a => { const d = D(a.docId), src = find(d, a.pageId), o = src.overlays.find(x => x.id === a.overlayId); snap(d); return a.target.map(id => { find(d, id).overlays.push({ ...clone(o), id: F.nextOv++ }); return id; }); },
    image_register: () => { const id = F.nextImg++; F.images[id] = { wPx: 300, hPx: 120 }; return { imageId: id, wPx: 300, hPx: 120 }; },
    image_register_file: () => H.image_register(), image_prepare: a => H.image_register(), overlay_get_images: () => F.images,
    vault_list: () => clone(F.vault), vault_status: () => ({ protected: true, dir: '/v', count: F.vault.length }),
    vault_add: a => { const it = { id: 'v' + F.nextVault++, name: a.name, kind: a.kind, createdAt: Date.now(), wPx: 300, hPx: 120 }; F.vault.push(it); return clone(it); },
    vault_delete: a => { F.vault = F.vault.filter(v => v.id !== a.id); }, vault_clear: () => { const n = F.vault.length; F.vault = []; return n; },
    vault_use: () => H.image_register(),
    page_text: a => { const d = D(a.docId), i = vis(d).findIndex(p => p.id === a.pageId); const w = wordsOf(d, i); return { hasTextLayer: !d.scan, text: w.map(x => x.t).join(' '), words: w }; },
    search_text: a => { const d = D(a.docId), hits = [], no = []; vis(d).forEach((p, i) => { if (d.scan) { no.push(p.id); return; } const rects = wordsOf(d, i).filter(w => w.t.includes(a.query)).map(w => w.rect); if (rects.length) hits.push({ pageId: p.id, rects }); }); return { hits, pagesWithoutText: no }; },
    scan_text_layers: a => { const d = D(a.docId); return vis(d).map(p => ({ pageId: p.id, hasText: !d.scan })); },
    get_toc: () => [],
    mask_find_pii: a => cands(D(a.docId), a.kinds), mask_find_words: a => cands(D(a.docId), [], a.words), mask_clear_candidates: () => {},
    mask_apply: a => { const d = D(a.docId); snap(d); for (const id of a.candidateIds) { const c = F.lastCands.find(x => x.id === id); if (c) find(d, c.pageId).overlays.push({ type: 'mask', id: F.nextOv++, rect: clone(c.rects[0]), color: a.color || '#000000', origin: 'pii' }); } return state(d); },
    save_document: a => { const d = D(a.docId); const masks = vis(d).some(p => p.overlays.some(o => o.type === 'mask')); d.dirty = false; return { path: a.path, pages: a.pageIds ? a.pageIds.length : vis(d).length, bytes: 123456, mode: masks ? 'safe_image' : 'normal', verify: masks ? { ok: true, charsFound: 0, secretsFound: 0, pagesChecked: vis(d).length } : null, warnings: [] }; },
    split_plan: a => { const d = D(a.docId), v = vis(d); const s = a.spec; let groups; if (s.kind === 'ranges') groups = s.ranges.split(',').map(r => { const [x, y] = r.split('-').map(Number); return v.slice(x - 1, (y || x)).map(p => p.id); }); else if (s.kind === 'every_n') { groups = []; for (let i = 0; i < v.length; i += s.n) groups.push(v.slice(i, i + s.n).map(p => p.id)); } else if (s.kind === 'single') groups = v.map(p => [p.id]); else if (s.kind === 'chapters') { const h = Math.ceil(v.length / 2); groups = [v.slice(0, h).map(p => p.id), v.slice(h).map(p => p.id)]; } else if (s.kind === 'selection') groups = [s.pageIds]; else groups = [v.map(p => p.id)]; return { parts: groups.map((g, i) => ({ name: `${d.name.replace(/\.pdf$/, '')}_${i + 1}.pdf`, pageIds: g })) }; },
    split_save: a => { const r = H.split_plan(a); return { files: r.parts.map(p => ({ path: a.dir + '/' + p.name, pages: p.pageIds.length, bytes: 5000, mode: 'normal', verify: null, warnings: [] })) }; },
    doc_to_images: a => ({ files: (a.pageIds || []).map((_, i) => `${a.dir}/x_${i + 1}.${a.format}`) }), doc_to_text: () => ({ chars: 120, pagesWithoutText: 0 }),
    blank_detect: () => [], inspect_hidden: () => ({ metadata: ['Author'], attachments: 0, annotations: 1, bookmarks: 0, hasJavascript: false, hasOpenAction: false, hasXmpMetadata: false, encrypted: false }),
    nup_document: a => state(newDoc(a.name, null, 2)), print_pages: () => {},
    doc_info: () => ({ title: F.docTitle || '', author: '홍길동', subject: '', keywords: '', creator: 'Word', producer: 'Microsoft Word', creationDate: 'D:20261201090000Z', modDate: 'D:20261210100000Z' }),
    title_file_name: () => F.titleName || null,
    pages_split_regions: a => { const d = D(a.docId); snap(d); const n = a.cols * a.rows, ids = [], out = []; for (const p of d.pages) { if (!a.pageIds.includes(p.id)) { out.push(p); continue; } for (let k = 0; k < n; k++) { const c = clone(p); c.id = F.nextPage++; c.crop = { l: (k % a.cols) / a.cols, t: Math.floor(k / a.cols) / a.rows, r: 1 - ((k % a.cols) + 1) / a.cols, b: 1 - (Math.floor(k / a.cols) + 1) / a.rows }; ids.push(c.id); out.push(c); } } d.pages = out; return { ...state(d), doc: state(d), newPageIds: ids }; },
    resize_document: a => state(newDoc(a.name, null, 2)),
    image_scan: a => (F.noImages ? { count: 0, unique: 0, pagesWithImages: 0 } : { count: 3, unique: 2, pagesWithImages: 2 }),
    extract_images: () => ({ files: ['/out/a_001_01.png', '/out/a_002_01.png'], duplicates: 1, small: 0 }),
    compare_documents: () => ({ pagesA: 3, pagesB: 4, changed: 1, same: 1, addedPages: 1, removedPages: 0, rows: [{ a: 1, b: 1, status: 'same', added: 0, removed: 0, pixel: 0 }, { a: null, b: 2, status: 'added', added: 5, removed: 0, pixel: null }, { a: 2, b: 3, status: 'changed', added: 1, removed: 1, pixel: .02 }] }),
    compare_detail: () => ({ textA: [{ t: '계약금', op: 'eq' }, { t: '100만원', op: 'del' }], textB: [{ t: '계약금', op: 'eq' }, { t: '200만원', op: 'ins' }], hasTextA: true, hasTextB: true, image: 'data:image/gif;base64,R0lGODlhAQABAIAAAP///wAAACH5BAEAAAAALAAAAAABAAEAAAICRAEAOw==', pixel: .02 }),
    batch_run: a => a.paths.map(p => (/bad/.test(p) ? { path: p, output: null, ok: false, error: '이 파일은 PDF 형식으로 읽을 수 없습니다', bytesIn: 10, bytesOut: 0, pages: 0, warnings: [] } : { path: p, output: a.dir + '/' + String(p).split('/').pop(), ok: true, error: null, bytesIn: 200000, bytesOut: 100000, pages: 3, warnings: [] })),
    clipboard_image: a => { if (!F.clipImage) return null; if (!a.asPage) return { image: H.image_register(), doc: null }; const d = newDoc('붙여넣은 그림.pdf', null, 1); d.dirty = true; return { image: null, doc: state(d) }; },
    capture_ready: () => null,
    images_to_document: a => { const d = newDoc(a.name, null, a.paths.length); d.dirty = true; return state(d); },
    ocr_engines: () => clone(F.ocrEngines), ocr_set_api_key: () => {}, ocr_clear_api_key: () => {},
    ocr_plan: a => { const ext = a.config.engine === 'claude' || a.config.engine === 'codex' || (a.config.engine === 'local_http' && !/localhost|127\.0\.0\.1/.test(a.config.baseUrl)); const id = 'p' + F.plans.size; const plan = { planId: id, engine: a.config.engine, external: ext, destination: ext ? 'api.anthropic.com' : '이 PC', pageIds: a.pageIds, totalPixels: 1e6, estimatedImageBytes: 5e5, warnings: ext ? ['요금이 발생하거나 사용 한도가 소모됩니다.'] : [] }; F.plans.set(id, plan); return clone(plan); },
    ocr_run: a => { const p = F.plans.get(a.planId); if (p.external && !a.confirmed) throw { code: 'CONFIRM_REQUIRED', message: '확인이 필요합니다' }; return { resultId: 'r1', engine: p.engine, pages: p.pageIds.map(id => ({ pageId: id, text: '인식된 글자', words: p.engine === 'windows' ? [{ t: '인식된', rect: { x: .1, y: .1, w: .2, h: .05 } }, { t: '글자', rect: { x: .35, y: .1, w: .15, h: .05 } }] : [] })), failures: [] }; },
    ocr_apply: a => { const d = D(a.docId); d.scan = false; d.ocrApplied = true; d.dirty = true; const st = state(d); st.pages.forEach(p => { p.hasOcr = true; }); return { doc: st, applied: vis(d).length, skipped: 0 }; },
    ocr_save_text: () => {}, ocr_discard: () => {}, ocr_save_searchable_pdf: () => ({ pages: 2 }),
    update_check: () => { if (!F.repoSet) throw { code: 'INVALID_ARG', message: '업데이트 저장소가 아직 설정되지 않았습니다' }; return clone(F.update); },
    update_download: async () => { await new Promise(r => setTimeout(r, 150)); emit('update-progress', { downloaded: 50, total: 100 }); await new Promise(r => setTimeout(r, 150)); F.updateDownloaded = true; },
    update_install: () => { if (!F.updateDownloaded) throw { code: 'INVALID_ARG', message: '내려받은 업데이트가 없습니다' }; F.installed = true; },
    open_releases_page: () => {},
  };
  F.lastCands = [];
  window.__TAURI__ = {
    core: { invoke: async (cmd, args = {}) => {
      F.calls.push({ cmd, args: clone(args) });
      const h = H[cmd]; if (!h) return err('INTERNAL', '알 수 없는 명령: ' + cmd);
      if (F.delay) await new Promise(r => setTimeout(r, F.delay));
      try { const r = await h(args); if (cmd.startsWith('mask_find')) F.lastCands = r.candidates; return r === undefined ? null : r; } catch (e) { return Promise.reject(e && e.code ? e : { code: 'INTERNAL', message: String(e && e.message || e) }); }
    } },
    event: { listen: async (name, cb) => { (F.handlers[name] ||= []).push(cb); return () => { F.handlers[name] = F.handlers[name].filter(x => x !== cb); }; } },
  };
})();
