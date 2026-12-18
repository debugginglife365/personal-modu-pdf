// 사용법: NODE_PATH=<playwright가 있는 node_modules> node tests/ui/run.cjs [이름 일부]
const { serve, launch, newApp } = require('./harness.cjs');
const specs = require('./specs.cjs');
(async () => {
  const filters = (process.argv[2] || '').split(',');
  const { server, url } = await serve(), browser = await launch();
  let pass = 0, fail = 0; const failed = [];
  for (const t of specs.filter(s => filters.some(f => s.name.includes(f)))) {
    const t0 = Date.now();
    try { await t.fn({ browser, url, newApp }); pass++; console.log(`PASS ${t.name} (${Date.now() - t0}ms)`); }
    catch (e) { fail++; failed.push(t.name); console.log(`FAIL ${t.name}\n     ${String(e && e.message || e).split('\n').slice(0, 6).join('\n     ')}`); }
  }
  await browser.close(); server.close();
  console.log(`\n${pass} passed, ${fail} failed`);
  process.exit(fail ? 1 : 0);
})();
