import assert from 'node:assert/strict'
import http from 'node:http'
import path from 'node:path'
import { pathToFileURL } from 'node:url'
import { createRequire } from 'node:module'

const require = createRequire(import.meta.url)
const puppeteer = require('/Users/lancepollard/base/crew/cluesurf/mesh/node_modules/puppeteer')

const bundlePath = process.env.MAKE_E2E_BUNDLE
const screenshotDir = process.env.MAKE_E2E_SCREENSHOTS || '/Users/lancepollard/base/crew/cluesurf/tmp'

if (!bundlePath) {
  throw new Error('MAKE_E2E_BUNDLE must point to the compiled tool/make ESM bundle')
}

const makeModule = await import(pathToFileURL(bundlePath).href)
const workspace = makeModule.createMakeWorkspace('/Users/lancepollard/base/crew/cluesurf/deck/fate/deck/fate/tool/make')

function parseCaskReply(raw) {
  const firstBreak = raw.indexOf('\n')
  const secondBreak = raw.indexOf('\n', firstBreak + 1)
  const status = Number.parseInt(raw.slice(0, firstBreak), 10) || 500
  const contentType = raw.slice(firstBreak + 1, secondBreak) || 'text/plain; charset=utf-8'
  const body = raw.slice(secondBreak + 1)
  return { status, contentType, body }
}

const server = http.createServer(async (req, res) => {
  const chunks = []
  for await (const chunk of req) {
    chunks.push(chunk)
  }
  const body = Buffer.concat(chunks).toString('utf8')
  const rawReply = makeModule.handleMakeRequest(
    workspace,
    req.method || 'GET',
    req.url || '/',
    body,
  )
  const parsed = parseCaskReply(rawReply)
  res.writeHead(parsed.status, { 'content-type': parsed.contentType })
  res.end(parsed.body)
})

await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve))
const address = server.address()
const baseUrl = `http://127.0.0.1:${address.port}`
console.log(`[e2e] Make live server listening at ${baseUrl}`)

const browser = await puppeteer.launch({
  headless: 'new',
  executablePath:
    process.env.CHROME_PATH ||
    '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
  args: ['--no-sandbox', '--disable-setuid-sandbox'],
})

const consoleErrors = []
const pageErrors = []

try {
  const page = await browser.newPage()
  await page.setViewport({ width: 1296, height: 860, deviceScaleFactor: 2 })

  page.on('console', (msg) => {
    if (msg.type() === 'error') {
      consoleErrors.push(msg.text())
    }
  })
  page.on('pageerror', (err) => {
    pageErrors.push(String(err))
  })

  // 1. Verify all 6 creation modules + /json render with HTTP 200 and active rail item
  const modules = [
    { slug: 'text', heading: 'Text' },
    { slug: 'terminal', heading: 'Terminal' },
    { slug: 'browser', heading: 'Browser' },
    { slug: 'inspector', heading: 'Inspector' },
    { slug: 'music', heading: 'Music' },
    { slug: 'agents', heading: 'Agents' },
  ]

  for (const mod of modules) {
    const response = await page.goto(`${baseUrl}/${mod.slug}`, { waitUntil: 'networkidle0' })
    assert.equal(response.status(), 200, `Expected HTTP 200 on /${mod.slug}`)
    const heading = await page.$eval('h1', (el) => el.textContent.trim())
    assert.equal(heading, mod.heading, `Expected h1="${mod.heading}" on /${mod.slug}`)
    const activeHref = await page.$eval('.nav-item.active', (el) => el.getAttribute('href'))
    assert.equal(activeHref, `/${mod.slug}`, `Expected active rail href="/${mod.slug}"`)
  }
  console.log('[e2e] PASS 1/6: All 6 Make creation modules render with HTTP 200 and active navigation')

  // Verify /json endpoint
  const jsonResponse = await fetch(`${baseUrl}/json`)
  assert.equal(jsonResponse.status, 200)
  const summary = await jsonResponse.json()
  assert.equal(summary.name, 'Make')
  assert.equal(summary.alternate_name, 'work')
  assert.equal(summary.text_buffers, 5)
  console.log('[e2e] PASS 2/6: /json returns deterministic workspace summary')

  // Capture Inspector screenshot
  await page.goto(`${baseUrl}/inspector`, { waitUntil: 'networkidle0' })
  const inspectorText = await page.evaluate(() => document.body.innerText)
  assert.ok(inspectorText.includes('POST /posts'))
  assert.ok(inspectorText.includes('ovh-prod-1'))
  await page.screenshot({ path: path.join(screenshotDir, 'make-e2e-inspector.png') })

  // 2. Universal Script Rendering on /text (LTR, Arabic/Hebrew RTL, Japanese Vertical-RL, Mongolian Vertical-LR)
  await page.goto(`${baseUrl}/text`, { waitUntil: 'networkidle0' })
  const tabLabels = await page.$$eval('.tab-pill', (els) => els.map((e) => e.textContent.trim()))
  assert.deepEqual(tabLabels, [
    'tool/make/code/cask.fate',
    'tool/make/code/scope.fate',
    'note/arabic-hebrew.txt',
    'note/japanese-vertical.txt',
    'note/mongolian-vertical.txt',
  ])
  await page.screenshot({ path: path.join(screenshotDir, 'make-e2e-ltr.png') })

  // Switch to Arabic/Hebrew RTL tab
  await Promise.all([
    page.waitForNavigation({ waitUntil: 'networkidle0' }),
    page.evaluate(() => {
      document.querySelectorAll('.tab-pill')[2].click()
    }),
  ])
  const rtlCheck = await page.evaluate(() => {
    const ta = document.getElementById('make-text-input')
    const style = getComputedStyle(ta)
    const rows = Array.from(document.querySelectorAll('.fate-editor-row')).map((r) => ({
      dir: r.getAttribute('dir'),
      text: r.textContent,
    }))
    return { dir: ta.getAttribute('dir'), computedDir: style.direction, rows }
  })
  assert.equal(rtlCheck.dir, 'rtl')
  assert.equal(rtlCheck.computedDir, 'rtl')
  assert.equal(rtlCheck.rows[0].dir, 'rtl')
  assert.ok(rtlCheck.rows[0].text.includes('مرحبا بالعالم'))
  assert.equal(rtlCheck.rows[1].dir, 'rtl')
  assert.ok(rtlCheck.rows[1].text.includes('שלום עולם'))
  assert.equal(rtlCheck.rows[2].dir, 'ltr')
  await page.screenshot({ path: path.join(screenshotDir, 'make-e2e-rtl.png') })

  // Switch to Japanese Vertical-RL tab
  await Promise.all([
    page.waitForNavigation({ waitUntil: 'networkidle0' }),
    page.evaluate(() => {
      document.querySelectorAll('.tab-pill')[3].click()
    }),
  ])
  const vrlCheck = await page.evaluate(() => {
    const ta = document.getElementById('make-text-input')
    const lines = document.querySelector('.fate-editor-lines')
    return {
      taMode: getComputedStyle(ta).writingMode,
      linesMode: getComputedStyle(lines).writingMode,
      value: ta.value,
    }
  })
  assert.equal(vrlCheck.taMode, 'vertical-rl')
  assert.equal(vrlCheck.linesMode, 'vertical-rl')
  assert.ok(vrlCheck.value.includes('縦書きの編集'))
  await page.screenshot({ path: path.join(screenshotDir, 'make-e2e-vertical-rl.png') })

  // Switch to Mongolian Vertical-LR tab
  await Promise.all([
    page.waitForNavigation({ waitUntil: 'networkidle0' }),
    page.evaluate(() => {
      document.querySelectorAll('.tab-pill')[4].click()
    }),
  ])
  const vlrCheck = await page.evaluate(() => {
    const ta = document.getElementById('make-text-input')
    return {
      taMode: getComputedStyle(ta).writingMode,
      value: ta.value,
    }
  })
  assert.equal(vlrCheck.taMode, 'vertical-lr')
  assert.ok(vlrCheck.value.includes('ᠮᠣᠩᠭᠣᠯ ᠪᠢᠴᠢᠭ'))
  console.log('[e2e] PASS 3/6: LTR, Arabic/Hebrew RTL, Japanese Vertical-RL, and Mongolian Vertical-LR verified in live Chrome CSS')

  // 3. Live Interactive Editing: Edit -> Undo -> Redo -> Replace All -> Save -> Writing Mode Dropdown
  await Promise.all([
    page.waitForNavigation({ waitUntil: 'networkidle0' }),
    page.evaluate(() => {
      document.querySelectorAll('.tab-pill')[0].click()
    }),
  ])

  const originalText = await page.$eval('#make-text-input', (el) => el.value)
  assert.ok(originalText.includes('task boot'))

  // Live edit via textarea onchange -> POST /text/set -> reload
  await Promise.all([
    page.waitForNavigation({ waitUntil: 'networkidle0' }),
    page.evaluate(() => {
      const ta = document.getElementById('make-text-input')
      ta.value = 'task boot\n  # live edited from Chrome E2E\n  run()'
      ta.dispatchEvent(new Event('change', { bubbles: true }))
    }),
  ])
  const afterEdit = await page.evaluate(() => ({
    value: document.getElementById('make-text-input').value,
    bar: document.querySelector('.fate-editor-bar').textContent,
  }))
  assert.ok(afterEdit.value.includes('# live edited from Chrome E2E'))
  assert.ok(afterEdit.bar.includes('modified'))

  // Click Undo
  await Promise.all([
    page.waitForNavigation({ waitUntil: 'networkidle0' }),
    page.evaluate(() => {
      const btn = Array.from(document.querySelectorAll('button')).find((b) => b.textContent.trim() === 'Undo')
      btn.click()
    }),
  ])
  const afterUndo = await page.$eval('#make-text-input', (el) => el.value)
  assert.equal(afterUndo, originalText)

  // Click Redo
  await Promise.all([
    page.waitForNavigation({ waitUntil: 'networkidle0' }),
    page.evaluate(() => {
      const btn = Array.from(document.querySelectorAll('button')).find((b) => b.textContent.trim() === 'Redo')
      btn.click()
    }),
  ])
  const afterRedo = await page.$eval('#make-text-input', (el) => el.value)
  assert.ok(afterRedo.includes('# live edited from Chrome E2E'))

  // Find & Replace All
  await page.type('#make-search-query', 'boot')
  await page.type('#make-replace-text', 'launch')
  await Promise.all([
    page.waitForNavigation({ waitUntil: 'networkidle0' }),
    page.evaluate(() => {
      const btn = Array.from(document.querySelectorAll('button')).find((b) => b.textContent.trim() === 'Replace All')
      btn.click()
    }),
  ])
  const afterReplace = await page.evaluate(() => ({
    value: document.getElementById('make-text-input').value,
    lines: document.querySelector('.fate-editor-lines').textContent,
  }))
  assert.ok(afterReplace.value.includes('task launch'))
  assert.ok(afterReplace.lines.includes('task launch'))

  // Click Save
  await Promise.all([
    page.waitForNavigation({ waitUntil: 'networkidle0' }),
    page.evaluate(() => {
      const btn = Array.from(document.querySelectorAll('button')).find((b) => b.textContent.trim() === 'Save')
      btn.click()
    }),
  ])
  const barAfterSave = await page.$eval('.fate-editor-bar', (el) => el.textContent)
  assert.ok(!barAfterSave.includes('modified'), 'Expected modified badge cleared after Save')
  console.log('[e2e] PASS 4/6: Live Chrome edit, Undo, Redo, Replace All, and Save all persisted cleanly')

  // 4. Mobile responsive viewport (390 x 844) overflow check
  await page.setViewport({ width: 390, height: 844, deviceScaleFactor: 2 })
  await page.goto(`${baseUrl}/text`, { waitUntil: 'networkidle0' })
  const mobileOverflow = await page.evaluate(() => ({
    scrollWidth: document.documentElement.scrollWidth,
    clientWidth: document.documentElement.clientWidth,
  }))
  assert.ok(
    mobileOverflow.scrollWidth <= mobileOverflow.clientWidth + 2,
    `Unexpected horizontal overflow on 390px mobile: ${JSON.stringify(mobileOverflow)}`,
  )
  await page.screenshot({ path: path.join(screenshotDir, 'make-e2e-mobile.png') })
  console.log('[e2e] PASS 5/6: Mobile 390x844 layout renders with zero horizontal overflow')

  // 5. Assert zero console errors and zero uncaught page errors
  assert.deepEqual(consoleErrors, [], `Console errors detected: ${consoleErrors.join('; ')}`)
  assert.deepEqual(pageErrors, [], `Page errors detected: ${pageErrors.join('; ')}`)
  console.log('[e2e] PASS 6/6: Zero browser console errors and zero uncaught page exceptions')
} finally {
  await browser.close()
  server.close()
}
