param([string]$Origin = 'http://localhost:3000', [switch]$EmotesOnly)
$ErrorActionPreference = 'Stop'
$session = 'video-window-regression'
$fixturePath = (Join-Path $PSScriptRoot 'video-window.html').Replace('\', '/')
$fixtureUrl = "$Origin/@fs/$fixturePath"

function Invoke-Browser {
    & agent-browser --session $session @args
    if ($LASTEXITCODE -ne 0) { throw "浏览器操作失败 $args" }
}

function Assert-Page([string]$Code) {
    $script = @'
(async () => {
  const assert = (condition, message) => { if (!condition) throw new Error(message); };
  const settle = () => new Promise((resolve) => setTimeout(resolve, 120));
  const button = (name) => document.querySelector(`button[aria-label="${name}"]`);
'@ + "`n" + $Code + "`n return 'passed'; })()"
    & agent-browser --session $session eval $script
    if ($LASTEXITCODE -ne 0) { throw '视频弹幕页面断言失败' }
}

function Test-TimelineDivider {
    $json = & agent-browser --session $session eval "(() => { const container = document.querySelector('.video-window-timelines').getBoundingClientRect(); const divider = document.querySelector('.video-window-divider').getBoundingClientRect(); return {x: divider.x + divider.width / 2, top: container.top + divider.height / 2, bottom: container.bottom - divider.height / 2, middle: container.top + container.height / 2}; })()"
    $layout = ($json -join "`n") | ConvertFrom-Json
    $x = [int]$layout.x
    $middle = [int]$layout.middle
    $top = [int][Math]::Floor($layout.top)
    $bottom = [int][Math]::Ceiling($layout.bottom)

    Invoke-Browser mouse move $x $middle
    Invoke-Browser mouse down
    Invoke-Browser mouse move $x $top
    Invoke-Browser mouse up
    Assert-Page @'
await settle();
const container = document.querySelector('.video-window-timelines').getBoundingClientRect();
const divider = document.querySelector('.video-window-divider');
const subtitle = document.querySelector('.video-timeline-pane[aria-label="字幕"]');
assert(divider.getAttribute('aria-valuenow') === '0', '拖动可到 0%');
assert(subtitle.getBoundingClientRect().height < 1 && subtitle.inert, '字幕完全折叠并退出键盘导航');
assert(Math.abs(divider.getBoundingClientRect().top - container.top) < 1, '分割栏抵达内容区顶端');
'@
    Invoke-Browser mouse move $x $top
    Invoke-Browser mouse down
    Invoke-Browser mouse move $x $middle
    Invoke-Browser mouse up
    Assert-Page @'
await settle();
assert(Math.abs(Number(document.querySelector('.video-window-divider').getAttribute('aria-valuenow')) - 50) <= 1, '顶部折叠后可重新拖开');
assert(!document.querySelector('.video-timeline-pane[aria-label="字幕"]').inert, '展开后恢复字幕交互');
'@
    Invoke-Browser mouse move $x $middle
    Invoke-Browser mouse down
    Invoke-Browser mouse move $x $bottom
    Invoke-Browser mouse up
    Assert-Page @'
await settle();
const container = document.querySelector('.video-window-timelines').getBoundingClientRect();
const divider = document.querySelector('.video-window-divider');
const danmaku = document.querySelector('.video-timeline-pane[aria-label="弹幕"]');
assert(divider.getAttribute('aria-valuenow') === '100', '拖动可到 100%');
assert(danmaku.getBoundingClientRect().height < 1 && danmaku.inert, '弹幕完全折叠并退出键盘导航');
assert(Math.abs(divider.getBoundingClientRect().bottom - container.bottom) < 1, '分割栏抵达内容区底部');
await new Promise((resolve) => setTimeout(resolve, 350));
assert(videoTest.saved.videoDanmakuAppearance.subtitleRatio === 1, '端点比例正常保存');
'@
    Invoke-Browser mouse move $x $bottom
    Invoke-Browser mouse down
    Invoke-Browser mouse move $x $middle
    Invoke-Browser mouse up
    Assert-Page @'
await settle();
assert(Math.abs(Number(document.querySelector('.video-window-divider').getAttribute('aria-valuenow')) - 50) <= 1, '底部折叠后可重新拖开');
assert(!document.querySelector('.video-timeline-pane[aria-label="弹幕"]').inert, '展开后恢复弹幕交互');
'@
    Invoke-Browser focus '.video-window-divider'
    Invoke-Browser press Home
    Assert-Page @'
assert(document.querySelector('.video-window-divider').getAttribute('aria-valuenow') === '0', 'Home 可折叠字幕');
'@
    Invoke-Browser press End
    Invoke-Browser press ArrowUp
    Assert-Page @'
assert(document.querySelector('.video-window-divider').getAttribute('aria-valuenow') === '95', '键盘可调整超过原 80% 上限');
'@
    Invoke-Browser press ArrowDown
    Assert-Page @'
assert(document.querySelector('.video-window-divider').getAttribute('aria-valuenow') === '100', '方向键可到达底部');
button('窗口设置').click(); await settle();
'@
    Invoke-Browser scrollintoview 'input[aria-label="字幕区域比例"]'
    Invoke-Browser focus 'input[aria-label="字幕区域比例"]'
    Invoke-Browser press Home
    Assert-Page @'
assert(document.querySelector('.video-window-divider').getAttribute('aria-valuenow') === '0', '设置滑块可到 0%');
'@
    Invoke-Browser press End
    Assert-Page @'
assert(document.querySelector('.video-window-divider').getAttribute('aria-valuenow') === '100', '设置滑块可到 100%');
document.querySelector('[aria-label="视频弹幕外观设置"] button[aria-label="关闭"]').click();
'@
    Invoke-Browser dblclick '.video-window-divider'
    Assert-Page @'
assert(document.querySelector('.video-window-divider').getAttribute('aria-valuenow') === '50', '双击恢复均分');
'@
    foreach ($ratio in @(0, 1)) {
        Invoke-Browser open "$fixtureUrl`?subtitleRatio=$ratio"
        Invoke-Browser wait 'main.video-danmaku-window'
        Assert-Page @'
await settle();
const ratio = Number(new URLSearchParams(location.search).get('subtitleRatio'));
assert(Number(document.querySelector('.video-window-divider').getAttribute('aria-valuenow')) === ratio * 100, '重新打开保留端点比例');
'@
    }
    Invoke-Browser open $fixtureUrl
    Invoke-Browser wait 'main.video-danmaku-window'
}

function Test-PrecisionSeek {
    $json = & agent-browser --session $session eval "document.querySelector('input[aria-label=视频播放进度]').getBoundingClientRect().toJSON()"
    $rect = ($json -join "`n") | ConvertFrom-Json
    $x = [int]($rect.x + $rect.width / 2)
    $y = [int]($rect.y + $rect.height / 2)
    $fineY = [int]($rect.y - 36)
    Invoke-Browser mouse move $x $y
    Invoke-Browser mouse down
    Invoke-Browser mouse move ($x + 20) $y
    Assert-Page @'
videoTest.coarseTime = Number(document.querySelector('[aria-label="视频播放进度"]').value);
assert(!document.querySelector('.video-seek-detail'), '横向拖动使用全片进度');
assert(videoTest.state.currentTime === 14, '拖动预览在松开时提交');
'@
    Invoke-Browser mouse move ($x + 20) $fineY
    Assert-Page @'
const input = document.querySelector('[aria-label="视频播放进度"]');
assert(document.querySelector('.video-seek-detail'), '向上移出唤出精调刻度');
assert(Math.abs(Number(input.value) - videoTest.coarseTime) < 0.1, '切入精调保持时间连续');
assert(document.querySelectorAll('input[type="range"][aria-label="视频播放进度"]').length === 1, '二级采用刻度带并共用同一滑动手势');
assert(document.querySelector('.video-seek-window') && document.querySelector('.video-seek-connector'), '局部范围与总进度保持视觉连接');
videoTest.fineTime = Number(input.value);
'@
    Invoke-Browser mouse move ($x + 60) $fineY
    Assert-Page @'
const time = Number(document.querySelector('[aria-label="视频播放进度"]').value);
const width = document.querySelector('[aria-label="视频播放进度"]').getBoundingClientRect().width - 12;
assert(Math.abs(time - videoTest.fineTime - 40 / width * 45) < 0.2, '15 分钟视频按 5% 范围精调');
videoTest.fineTime = time;
'@
    Invoke-Browser mouse move ($x + 60) $y
    Assert-Page @'
assert(!document.querySelector('.video-seek-detail'), '向下移回恢复全片调节');
assert(Math.abs(Number(document.querySelector('[aria-label="视频播放进度"]').value) - videoTest.fineTime) < 0.1, '退出精调保持时间连续');
'@
    Invoke-Browser mouse up
    Assert-Page @'
await settle();
assert(Math.abs(videoTest.state.currentTime - videoTest.fineTime) <= 0.1, '松开后提交精调时间');
await videoTest.broadcast({duration: 36_000, currentTime: 14}); await settle();
'@
    Invoke-Browser mouse move $x $y
    Invoke-Browser mouse down
    Invoke-Browser mouse move $x $fineY
    Assert-Page @'
const root = document.querySelector('.video-seek');
const start = parseFloat(root.style.getPropertyValue('--seek-range-left'));
const end = parseFloat(root.style.getPropertyValue('--seek-range-right'));
assert(Math.abs((end - start) / 100 * videoTest.state.duration - 120) < 0.01, '超长视频精调最多覆盖两分钟');
'@
    Invoke-Browser press Escape
    Invoke-Browser mouse up
    Assert-Page @'
assert(!document.querySelector('.video-seek-detail') && !document.querySelector('[data-scrubbing]'), 'Esc 取消并释放捕获');
assert(videoTest.state.currentTime === 14, '取消后保留原播放位置');
await videoTest.broadcast({duration: 900}); await settle();
'@
    Invoke-Browser focus 'input[aria-label="视频播放进度"]'
    Invoke-Browser press ArrowRight
    Assert-Page @'
await settle();
assert(Math.abs(videoTest.state.currentTime - 14.1) < 0.01, '保留原生方向键精度');
await videoTest.broadcast({currentTime: 14}); await settle();
'@
    Invoke-Browser mouse move $x $y
    Invoke-Browser mouse down
    Invoke-Browser mouse move $x $fineY
    Assert-Page @'
await videoTest.broadcast({loading: true}); await settle();
assert(!document.querySelector('[data-scrubbing]'), '媒体重新加载时取消未完成的拖动');
'@
    Invoke-Browser mouse up
    Assert-Page @'
assert(videoTest.state.currentTime === 14, '取消捕获后松开不提交旧时间');
await videoTest.broadcast({loading: false}); await settle();
'@
    Invoke-Browser mouse move $x $y
    Invoke-Browser mouse down
    Invoke-Browser mouse move $x $fineY
    Assert-Page @'
const input = document.querySelector('[aria-label="视频播放进度"]');
input.dispatchEvent(new PointerEvent('pointercancel', {pointerId: 999, bubbles: true}));
assert(document.querySelector('[data-scrubbing]'), '其他指针取消不会中断当前拖动');
input.dispatchEvent(new PointerEvent('pointercancel', {pointerId: 1, bubbles: true}));
assert(!input.hasPointerCapture(1), '指针取消释放捕获');
await settle();
assert(!document.querySelector('[data-scrubbing]'), '指针取消收起精调');
'@
    Invoke-Browser mouse up
}

function Test-WindowAppearance {
    Assert-Page @'
videoTest.initialSettings = structuredClone(videoTest.settingsStore.getState().settings);
'@
    Invoke-Browser click 'button[aria-label="窗口设置"]'
    Invoke-Browser click 'button[aria-label="主题"]'
    Invoke-Browser find role option click --name '浅色' --exact
    Invoke-Browser focus 'input[aria-label="背景不透明度"]'
    Invoke-Browser press Home
    Assert-Page @'
await settle();
const style = getComputedStyle(document.querySelector('main'));
assert(!document.documentElement.classList.contains('dark'), '浅色主题生效');
assert(style.borderTopWidth === '0px' && style.outlineWidth === '0px' && style.boxShadow === 'none', '低不透明度浅色窗口没有外描边');
assert(style.backgroundColor.includes('/ 0.1)'), '背景保留 10% 不透明度');
assert(style.clipPath.includes('8px'), '复用弹幕窗口的圆角裁切');
'@
    Invoke-Browser click 'button[aria-label="主题"]'
    Invoke-Browser find role option click --name '深色' --exact
    Assert-Page @'
await settle();
const style = getComputedStyle(document.querySelector('main'));
assert(document.documentElement.classList.contains('dark'), '深色主题生效');
assert(style.borderTopWidth === '0px' && style.boxShadow === 'none' && style.backgroundColor.includes('/ 0.1)'), '低不透明度深色窗口没有外描边');
'@
    Invoke-Browser click 'button[aria-label="主题"]'
    Invoke-Browser find role option click --name '跟随系统' --exact
    Invoke-Browser set media light
    Assert-Page @'
await settle();
assert(!document.documentElement.classList.contains('dark'), '响应系统浅色主题');
'@
    Invoke-Browser set media dark
    Assert-Page @'
await settle();
assert(document.documentElement.classList.contains('dark'), '响应系统深色主题');
videoTest.setBackground([36, 58, 96]);
videoTest.iconUpdates = videoTest.calls.filter(({command}) => command === 'set_brand_accent').length;
document.documentElement.dataset.themeStorageKey = 'test-theme';
localStorage.setItem('test-theme', 'system');
'@
    Invoke-Browser click 'button[aria-label="主题"]'
    Invoke-Browser find role option click --name '跟随背景' --exact
    Assert-Page @'
await new Promise((resolve) => setTimeout(resolve, 300));
const main = document.querySelector('main');
const palette = () => ['--app-page', '--app-surface', '--ink', '--ink-muted', '--brand-rgb'].map(key => getComputedStyle(main).getPropertyValue(key));
const cool = palette();
const channels = () => videoTest.settingsStore.getState().backgroundThemeOverride.color;
const [redCool, greenCool, blueCool] = channels();
assert(blueCool > greenCool && greenCool > redCool, '蓝灰背景取样保留蓝色调');
assert(main.hasAttribute('data-glass') && !main.querySelector('.danmaku-backdrop'), '原生玻璃不叠加延迟的背景画布');
assert(videoTest.calls.some(c => c.command === 'set_danmaku_glass' && c.args.enabled), '视频窗启用系统毛玻璃');
assert(document.documentElement.matches('.dark[data-adaptive]'), '偏暗屏幕背景使用亮字');
assert(document.querySelector('button[aria-label="主题"]').textContent.includes('跟随背景'), '背景跟随选项保持选中');
videoTest.setBackground([38, 57, 97]);
await settle(); await settle();
assert(String(cool) === String(palette()), '微小采样噪声不改变配色');
videoTest.setBackground([96, 42, 24]);
await new Promise(resolve => setTimeout(resolve, 600));
const warm = palette();
const [redWarm, greenWarm, blueWarm] = channels();
assert(redWarm > greenWarm && greenWarm > blueWarm, '暖色背景柔化后仍保留暖色调');
assert(document.documentElement.matches('.dark') && [0,1,4].every(i => warm[i] !== cool[i]) && warm[2] === cool[2] && warm[3] === cool[3], '同为暗背景，冷暖色调整底色、面板和强调色，整窗字色稳定');
assert(Number(getComputedStyle(main).getPropertyValue('--bg-a')) === 0.1, '自适应保留玻璃覆色透明度设置');
const input = main.querySelector('.video-window-input > input');
assert(input.matches('.danmaku-compose-field') && getComputedStyle(input).color === 'rgb(255, 255, 255)' && getComputedStyle(input).textShadow !== 'none', '视频输入框使用整窗字色和描边');
assert(getComputedStyle(input).caretColor === getComputedStyle(input).color, '视频输入光标跟随字色');
videoTest.setBackground(null);
await settle(); await settle();
assert(String(warm) === String(palette()), '采样失败时保留最近配色');
videoTest.setBackground([118, 118, 118]);
await new Promise(resolve => setTimeout(resolve, 600));
assert(document.documentElement.matches('.dark') && palette()[0] !== warm[0], '中间亮度保持文字方向，底色依然变化');
videoTest.setBackground([255, 255, 255]);
await settle(); await settle();
assert(!document.documentElement.matches('.dark'), '纯白背景使用暗字');
assert(videoTest.calls.filter(({command}) => command === 'set_brand_accent').length === videoTest.iconUpdates, '自适应配色不改变托盘图标');
assert(localStorage.getItem('test-theme') === 'system', '采样不覆盖启动主题');
delete document.documentElement.dataset.themeStorageKey;
localStorage.removeItem('test-theme');
assert(videoTest.calls.some(({command}) => command === 'sample_background_grid'), '调用背景颜色采样');
// 横跨深浅分界的同一行（含时间和正文）永不逐字换色。
const split = reverse => ({columns: 16, rows: 12, rgb: Array.from({length: 16 * 12 * 3}, (_, i) => (i % 48 < 24) !== reverse ? 0 : 255)});
const visibleLine = () => [...main.querySelectorAll('.video-timeline-line')].find(el => {
  const r=el.getBoundingClientRect(); return r.top>60 && r.bottom<innerHeight-70;
});
videoTest.setGrid(split(false));
await settle(); await settle(); await settle();
const row = visibleLine();
const assertUniform = () => {
  assert(row && getComputedStyle(row).color === 'rgb(255, 255, 255)', '等分黑白背景偏向整行白字');
  const content = row.querySelector('.content-typography');
  const style = getComputedStyle(content);
  assert(style.backgroundImage === 'none' && style.webkitTextFillColor === style.color && style.textShadow !== 'none', '字幕使用纯色文字和轻阴影');
  assert(!row.querySelector('[data-local-ink]') && getComputedStyle(row).backgroundClip !== 'text', '字幕时间和正文共用整窗判断');
};
assertUniform();
videoTest.setGrid(split(true));
await settle(); await settle(); await settle();
assertUniform();
videoTest.setGrid({columns:16,rows:12,rgb:Array.from({length:16*12*3},(_,i)=>i<16*6*3 ? 0:255)});
await settle(); await settle(); await settle();
const rowInk = Array.from(main.querySelectorAll('.video-timeline-line, .video-timeline-time, .danmaku-compose-field, .danmaku-window-titlebar > span'), e => getComputedStyle(e).color);
assert(rowInk.length > 4 && rowInk.every(c => c === 'rgb(255, 255, 255)'), '上暗下亮时所有字幕、时间、标题与输入框统一白字');
assert(videoTest.calls.some(c => c.command === 'set_danmaku_glass' && c.args.enabled && c.args.refresh), '大幅换景后刷新 Windows 毛玻璃');
assert(videoTest.calls.some(({command,args}) => command === 'update_settings' && args.settings.appearance.autoThemeFromBackground), '背景跟随设置持久化');
'@
    Assert-Page @'
// 暂停在过渡中间检查同一帧，避免对浏览器刷新率和机器负载作假设。
const main = document.querySelector('main[data-glass]');
const {settings, patchSettings, setBackgroundThemeOverride: setTheme} = videoTest.settingsStore.getState();
const motion = value => patchSettings({appearance: {...settings.appearance, motion: value}});
const light = {mode: 'light', color: [255,255,255]}, dark = {mode: 'dark', color: [12,15,23]};
const ink = () => getComputedStyle(main).color;
const group = () => [main, main.querySelector('header'), main.querySelector('.video-seek-fill')].map(el => getComputedStyle(el).backgroundColor);
const transitions = () => main.getAnimations({subtree:true}).filter(a => a.transitionProperty);
motion('enabled');
for (const target of [light, dark]) {
  const from = ink(), before = group();
  setTheme(target);
  const first = ink();
  const animations = transitions();
  const fade = animations.find(a => a.transitionProperty === '--glass-ink');
  assert(fade && first !== from, '取色后首帧立即开始换色');
  const timing = fade.effect.getTiming();
  assert(timing.duration <= 160 && animations.some(a => a.effect.target === main && a.transitionProperty === 'background-color' &&
    ['duration','delay','easing'].every(k => a.effect.getTiming()[k] === timing[k])), '玻璃覆色与字色共用短过渡');
  animations.forEach(a => { a.pause(); a.currentTime = timing.duration / 3; });
  const middle = ink(), during = group();
  const input = main.querySelector('input.danmaku-compose-field');
  const text = [input, main.querySelector('.danmaku-window-titlebar > span'), main.querySelector('.danmaku-window-icon:not(.is-active) svg'), main.querySelector('.video-timeline-line')];
  assert(text.every(el => getComputedStyle(el).color === middle) && getComputedStyle(input).caretColor === middle &&
    getComputedStyle(input,'::placeholder').color === middle, '过渡中标题、图标、字幕、输入框、光标和占位符同色');
  animations.forEach(a => a.finish());
  const after = group();
  assert(ink() === (target === light ? 'rgb(16, 16, 16)' : 'rgb(255, 255, 255)') && middle !== first && middle !== ink(), '深浅双向平滑到达目标字色');
  assert(during.every((c,i) => c !== before[i] && c !== after[i]), '玻璃底色、标题栏和进度条均有中间色');
}
motion('reduced');
setTheme(light);
assert(ink() === 'rgb(16, 16, 16)' && !transitions().some(a => a.transitionProperty.startsWith('--glass-')), '减少动态效果时直接切换');
setTheme(dark);
motion(settings.appearance.motion);
'@
    Invoke-Browser click 'button[aria-label="主题"]'
    Invoke-Browser find role option click --name '跟随系统' --exact
    Invoke-Browser set media light
    Assert-Page @'
await settle();
assert(videoTest.settingsStore.getState().backgroundThemeOverride === null, '关闭背景跟随清除主题覆盖');
assert(!document.documentElement.hasAttribute('data-adaptive') && !document.querySelector('[data-glass], [data-reading-veil], [data-local-text], [data-local-ink]'), '关闭后移除底图和局部文字覆盖');
const sampleCount = () => videoTest.calls.filter(({command}) => command === 'sample_background_grid').length;
const stopped = sampleCount();
await settle(); await settle();
assert(sampleCount() === stopped, '关闭后停止采样');
assert(videoTest.calls.filter(c => c.command === 'set_danmaku_glass').at(-1).args.enabled === false, '关闭后清除系统毛玻璃');
'@
    Assert-Page @'
const { patchSettings, settings } = videoTest.settingsStore.getState();
patchSettings({
  visual: { ...settings.visual, light: { ...settings.visual.light, background: '#EDF6F1', contentFontFamily: 'serif' } },
  appearance: { ...settings.appearance, titleBarButtons: { ...settings.appearance.titleBarButtons, pin: false } },
});
await settle();
assert(getComputedStyle(document.querySelector('main')).getPropertyValue('--app-page').trim().toUpperCase() === '#EDF6F1', '跟随主窗口保存的背景颜色');
assert(/SimSun|宋体/.test(getComputedStyle(document.querySelector('.content-typography')).fontFamily), '内容字体应用到字幕与弹幕');
assert(!document.querySelector('.danmaku-window-titlebar button[aria-label="取消置顶"]'), '标题栏按钮隐藏即时生效');
assert(document.querySelector('.danmaku-window-titlebar button[aria-label="退出弹幕模式，返回视频页"]'), '退出入口始终可用');
'@
    Invoke-Browser click '[aria-label="视频弹幕外观设置"] button[aria-label="关闭"]'
    Assert-Page @'
videoTest.settingsStore.getState().setSettings(videoTest.initialSettings);
await settle();
assert(document.querySelector('.danmaku-window-titlebar button[aria-label="取消置顶"]'), '恢复标题栏按钮');
'@
}

function Test-EmoticonPermissions {
    Invoke-Browser open "$fixtureUrl`?surface=live&sender=second"
    Invoke-Browser set viewport 460 640
    Invoke-Browser wait 'textarea[aria-label="发送直播弹幕"]'
    Assert-Page @'
await settle();
button('展开功能栏').click(); await settle();
const titled = title => [...document.querySelectorAll('button')].find(b => b.title === title);
const switchTo = async (from, to) => {
  titled(from).click(); await settle();
  const item = [...document.querySelectorAll('button')].find(b => b.textContent.includes(to));
  assert(item, '可选择发送账号 ' + to);
  item.click(); await settle();
};
titled('表情').click(); await settle();
assert(titled('包-1001-second') && titled('晚安 (专属)').disabled, '重建窗口按发送账号恢复权限');
titled('收藏').click(); await settle();
assert(titled('晚安 (专属)').disabled, '收藏不能绕开当前账号权限');
titled('晚安 (专属)').click(); await settle();
assert(!videoTest.calls.some(c => c.command === 'send_emoticon'), '锁定表情不触发发送');
videoTest.delayEmotes();
button('刷新表情').click(); await settle();
assert(videoTest.calls.some(c => c.command === 'get_emoticons' && c.args.force && c.args.accountId === 'second'), '手动刷新绑定当前发送账号');
await switchTo('第二账号', '测试账号');
videoTest.unblockEmotes(); await settle(); await settle();
assert(titled('包-1001-test') && !titled('包-1001-second') && !titled('晚安').disabled, '切换后旧请求不会锁定有权限的账号');
await switchTo('测试账号', '第二账号');
assert(titled('晚安 (专属)').disabled, '切回时锁定权限保持独立');
await videoTest.emit('account-switched', { accountId: 'test' }); await settle();
assert(titled('测试账号') && !titled('晚安').disabled, '切换主账号时清除发送覆盖');
assert(videoTest.calls.filter(c => c.command === 'get_sending_account_id').length === 1, '同一窗口只初始化一次发送账号');
titled('晚安').click(); await settle();
const sent = videoTest.calls.find(c => c.command === 'send_emoticon');
assert(sent?.args.accountId === 'test' && JSON.parse(sent.args.emoticonOptions).sender === 'test', '收藏发送使用当前账号与当前包参数');
titled('自动发送').click(); await settle();
[...document.querySelectorAll('[role=tab]')].find(b => b.textContent === '表情').click(); await settle();
titled('晚安').click(); await settle();
assert(!button('开始').disabled, '可选择已解锁的自动发送表情');
await switchTo('测试账号', '第二账号');
assert(titled('晚安').disabled && button('开始').disabled, '切号后清空自动发送选择并禁用无权限表情');
assert(!videoTest.calls.some(c => c.command === 'start_auto_send'), '不自动启动发送');
'@
    Write-Output '表情权限与切号回归通过'
}

try {
    Test-EmoticonPermissions
    if ($EmotesOnly) { return }
    Invoke-Browser open $fixtureUrl
    Invoke-Browser set viewport 440 680
    Invoke-Browser wait 'main.video-danmaku-window'
    Test-WindowAppearance
    Test-PrecisionSeek
    Test-TimelineDivider
    Assert-Page @'
await settle();
assert(document.querySelectorAll('.video-timeline-pane').length === 2, '上下两个时间轴');
assert(document.querySelectorAll('.video-timeline-line').length < 100, '高密度弹幕虚拟滚动');
assert(document.querySelectorAll('.video-timeline-time').length > 0, '默认显示行内时间');
assert(document.querySelector('.danmaku-window-titlebar').scrollWidth <= innerWidth, '标题栏完整显示');
document.querySelector('[aria-label="字幕"] .video-timeline-line[title="跳转到 00:00:20"]').click();
await settle();
assert(videoTest.state.currentTime === 20, '点击字幕跳转');
assert(document.querySelector('[aria-label="弹幕"] [aria-current="true"]'), '弹幕随字幕定位');
document.querySelector('[aria-label="弹幕"] .video-timeline-line').click();
await settle();
assert(videoTest.calls.some(({command,args}) => command === 'control_video_playback' && args.control.action === 'seek'), '点击弹幕共用播放时间轴');
button('暂停音频').click(); await settle();
assert(videoTest.state.playing === false, '播放暂停');
button('静音').click(); await settle();
assert(videoTest.state.volume === 0, '静音');
button('取消静音').click(); await settle();
assert(videoTest.state.volume === 50, '恢复原音量');
await videoTest.broadcast({currentTime: 725}); await settle();
assert(videoTest.calls.some(({command,args}) => command === 'get_video_danmaku' && args.segment === 3), '跨六分钟分段加载');
const oldTime = videoTest.state.currentTime;
await videoTest.emit('video-playback', {...videoTest.state, revision: 0, currentTime: 0}); await settle();
assert(Number(document.querySelector('[aria-label="视频播放进度"]').value) === oldTime, '忽略过期快照');
'@
    Invoke-Browser fill 'input[aria-label="发送视频弹幕"]' '本地回归弹幕'
    Invoke-Browser click 'button[aria-label="发送弹幕"]'
    Assert-Page @'
await settle();
const sent = videoTest.calls.filter(({command}) => command === 'send_video_danmaku');
assert(sent.length === 1 && sent[0].args.cid === 101 && sent[0].args.progress === 725, '发送目标分 P 与当前进度');
assert(document.querySelector('[aria-label="发送视频弹幕"]').value === '', '发送成功清空输入');
await videoTest.setErrors({send: true}); await settle();
'@
    Invoke-Browser fill 'input[aria-label="发送视频弹幕"]' '失败后保留草稿'
    Invoke-Browser click 'button[aria-label="发送弹幕"]'
    Assert-Page @'
await settle();
assert(document.querySelector('[aria-label="发送视频弹幕"]').value === '失败后保留草稿', '发送失败保留输入');
await videoTest.setErrors({}); await settle();
const input = document.querySelector('[aria-label="发送视频弹幕"]');
const before = videoTest.calls.filter(({command}) => command === 'send_video_danmaku').length;
input.dispatchEvent(new CompositionEvent('compositionstart', {bubbles: true}));
input.dispatchEvent(new KeyboardEvent('keydown', {key: 'Enter', isComposing: true, bubbles: true, cancelable: true}));
input.dispatchEvent(new CompositionEvent('compositionend', {bubbles: true}));
assert(videoTest.calls.filter(({command}) => command === 'send_video_danmaku').length === before, '输入法确认回车不发送');
button('窗口设置').click(); await settle();
assert(document.querySelector('[aria-label="视频弹幕外观设置"]'), '精简外观设置');
assert(!document.querySelector('[aria-label="视频弹幕外观设置"]').textContent.includes('礼物'), '设置适配视频功能');
assert([...document.querySelectorAll('label.panel-check')].find((label) => label.textContent.includes('字幕与弹幕自动跟随')).querySelector('input').checked, '旧设置缺少字段时补默认值');
'@
    Assert-Page @'
[...document.querySelectorAll('label.panel-check')].find((label) => label.textContent.includes('显示行内时间')).querySelector('input').click();
await settle();
assert(document.querySelectorAll('.video-timeline-time').length === 0, '显示时间开关');
document.querySelector('[aria-label="视频弹幕外观设置"] button[aria-label="关闭"]').click();
button('切换视频').click(); await settle();
assert(document.querySelector('[aria-label="切换视频"]').getAttribute('aria-pressed') === 'true', '播放列表开启');
button('切换视频').click(); await settle();
assert(document.querySelector('button[aria-label="切换视频"]').getAttribute('aria-pressed') === 'false', '再次点击收起播放列表');
button('切换视频').click(); await settle();
document.querySelectorAll('.video-window-panel-host .panel-list button')[1].click(); await settle();
assert(videoTest.state.cid === 102, '切换分 P');
assert(document.body.textContent.includes('这个视频还没有字幕'), '空字幕');
assert(document.body.textContent.includes('当前时段还没有弹幕'), '空弹幕');
videoTest.setAnonymous(true); await settle();
assert(document.querySelector('[aria-label="发送视频弹幕"]').disabled, '匿名模式禁发');
button('锁定位置').click(); await settle();
const dragCount = videoTest.calls.filter(({command}) => command === 'plugin:window|start_dragging').length;
document.querySelector('.danmaku-window-titlebar > span').dispatchEvent(new MouseEvent('mousedown', {button: 0, bubbles: true})); await settle();
assert(videoTest.calls.filter(({command}) => command === 'plugin:window|start_dragging').length === dragCount, '锁定后标题栏停止拖动');
button('解锁位置').click(); await settle();
videoTest.setCursor({x: -200, y: -200});
button('开启隐身（鼠标离开自动隐藏）').click();
const opacityLayer = document.querySelector('main').parentElement;
for (let attempt = 0; attempt < 20 && getComputedStyle(opacityLayer).opacity !== '0'; attempt++) {
  await new Promise((resolve) => setTimeout(resolve, 50));
}
assert(getComputedStyle(opacityLayer).opacity === '0', '离开窗口后隐身');
videoTest.setCursor({x: 30, y: 20});
for (let attempt = 0; attempt < 20 && getComputedStyle(opacityLayer).opacity !== '1'; attempt++) {
  await new Promise((resolve) => setTimeout(resolve, 50));
}
assert(getComputedStyle(opacityLayer).opacity === '1', '悬停后显形');
button('关闭隐身').click();
button('开启窗口透传').click();
videoTest.setCursor({x: 5, y: 90}); await settle();
assert(videoTest.calls.filter(({command}) => command === 'plugin:window|set_ignore_cursor_events').at(-1).args.value === true, '内容空白区透传');
videoTest.setCursor({x: 15, y: 20}); await settle();
assert(videoTest.calls.filter(({command}) => command === 'plugin:window|set_ignore_cursor_events').at(-1).args.value === false, '交互区恢复鼠标事件');
button('关闭窗口透传').click(); await settle();
assert(!button('仅输入框模式') && document.querySelector('.video-window-timelines'), '视频窗保持完整形态');
'@
    Invoke-Browser set viewport 360 420
    Assert-Page @'
await settle();
assert(document.documentElement.scrollWidth <= innerWidth, '窄窗口无横向溢出');
assert(document.querySelector('.danmaku-window-titlebar').scrollWidth <= innerWidth, '窄窗口保留全部窗口按钮');
assert(document.querySelector('.video-window-footer').getBoundingClientRect().bottom <= innerHeight, '底部输入框保持可见');
document.documentElement.classList.add('dark');
await videoTest.broadcast({index: 0, cid: 101, currentTime: 20}); await settle();
for (const pane of document.querySelectorAll('.video-timeline-pane')) {
  const current = pane.querySelector('[aria-current="true"]');
  const viewport = pane.querySelector('.video-timeline-scroll');
  if (current && viewport) {
    assert(current.getBoundingClientRect().top >= viewport.getBoundingClientRect().top - 1, '动态行高下当前行可见');
    assert(current.getBoundingClientRect().bottom <= viewport.getBoundingClientRect().bottom + 1, '窄窗口当前行保持可见');
  }
}
await videoTest.setErrors({subtitle: true, danmaku: true});
await new Promise((resolve) => setTimeout(resolve, 2400));
assert(document.body.textContent.includes('字幕读取失败'), '字幕失败提示');
assert(document.body.textContent.includes('弹幕读取失败'), '弹幕失败提示');
await videoTest.setErrors({}); await settle();
assert(document.querySelectorAll('.video-timeline-line').length > 0, '失败后恢复');
'@
    Invoke-Browser open "$fixtureUrl`?surface=live"
    Invoke-Browser set viewport 460 640
    Invoke-Browser wait 'textarea[aria-label="发送直播弹幕"]'
    Assert-Page @'
await settle();
assert(document.querySelector('.danmaku-window-titlebar').textContent.includes('测试主播甲'), '真实直播页面使用共享标题栏');
assert(document.querySelector('.danmaku-window-audio'), '真实直播页面使用共享音量栏');
assert(!document.querySelector('.video-window-timelines'), '直播页面挂载直播内容');
assert(button('展开功能栏') && !button('收起功能栏'), '功能栏默认收起并提供展开按钮');
assert(!document.querySelector('button[title="设置"]'), '默认收起时不显示功能栏按钮');
button('展开功能栏').click(); await settle();
assert(button('收起功能栏') && document.querySelector('button[title="设置"]'), '点击展开按钮后显示功能栏');
assert(videoTest.calls.filter(c => c.command === 'update_settings').at(-1).args.settings.appearance.danmakuWindow.functionBarExpanded === true, '展开状态写入设置持久化');
await videoTest.emit('danmaku-received', {id:'live-dm',contributionRank:1,roomId:1001,type:'danmaku',uid:10,username:'测试观众',content:'直播消息接入回归',timestamp:Date.now()});
await videoTest.emit('danmaku-received', {id:'live-sc',roomId:1001,type:'superChat',uid:11,username:'醒目留言观众',content:'直播醒目留言回归',price:30,timestamp:Date.now()});
await videoTest.emit('danmaku-received', {id:'live-rank',roomId:1001,type:'onlineRank',uid:0,username:'',content:'在线榜',timestamp:Date.now()});
await videoTest.emit('danmaku-received', {id:'live-entry',roomId:1001,type:'entry',uid:12,username:'进场观众',content:'进入了直播间',timestamp:Date.now()});
await new Promise((resolve) => setTimeout(resolve, 300));
assert(document.body.textContent.includes('直播消息接入回归'), '直播弹幕栏继续接收事件');
const { settings, patchSettings } = videoTest.settingsStore.getState();
videoTest.setBackground([16, 58, 88]);
// 下方榜一配色断言针对经典徽章，独立于用户默认的徽章样式。
patchSettings({appearance: {...settings.appearance, badgeStyle: 'classic', autoThemeFromBackground: true, danmakuWindow: {...settings.appearance.danmakuWindow, accentMode: 'custom', accentColor: '#5DC08D'}}});
await settle(); await settle();
const liveWindow = document.querySelector('.danmaku-bg-main');
const cool = getComputedStyle(liveWindow).getPropertyValue('--app-page');
assert(liveWindow.hasAttribute('data-glass'), '直播窗启用玻璃');
const idle = liveWindow.querySelector('button.transition:not(:hover)');
assert(idle && !/color|all/.test(getComputedStyle(idle).transitionProperty), '自动换色不应反复触发空闲按钮的颜色过渡');
const message = [...document.querySelectorAll('.danmaku-body')].find(item => item.textContent.includes('直播消息接入回归'));
const row = message.closest('.danmaku-message');
assert(getComputedStyle(message).color === 'rgb(255, 255, 255)', '深色背景使用白字');
const editor = liveWindow.querySelector('textarea');
const field = editor.closest('.danmaku-compose-field');
const fieldStyle = getComputedStyle(field);
assert(getComputedStyle(editor).color === getComputedStyle(message).color, '直播输入区与深底弹幕共用浅字');
assert(getComputedStyle(editor).caretColor === getComputedStyle(editor).color && fieldStyle.boxShadow === 'none' && fieldStyle.borderRadius === '0px', '全宽玻璃输入区无描边圆角且保留可见光标');
const alpha = getComputedStyle(field).backgroundColor.match(/(?:, |\/ )([\d.]+)\)$/);
assert(alpha && Number(alpha[1]) < 0.1, '输入框轻覆色保留背景');
const idleFill = fieldStyle.backgroundColor;
editor.focus(); await settle();
assert(fieldStyle.backgroundColor !== idleFill && document.activeElement === editor, '全宽输入框聚焦显示背景反馈');
editor.blur();
assert(getComputedStyle(row).backgroundImage === 'none' && getComputedStyle(message).textShadow.includes('0, 0, 0'), '白字配黑边，不裁剪字形');
const rank = row.querySelector('.danmaku-contribution-rank-1');
assert(rank && getComputedStyle(rank).textShadow === 'none' && getComputedStyle(rank).color === 'rgb(255, 225, 138)', '深色模式榜一使用亮字且无黑色阴影');
videoTest.setBackground([86, 46, 18]);
await settle(); await settle();
assert(getComputedStyle(liveWindow).getPropertyValue('--app-page') !== cool && document.documentElement.matches('.dark'), '同一明暗下直播窗实际底色跟随色调');
assert(getComputedStyle(liveWindow).getPropertyValue('--brand-rgb').trim() === '93 192 141', '保留独立强调色');
videoTest.setBackground([255,255,255]);
await settle(); await settle(); await settle();
assert(getComputedStyle(message).color === 'rgb(16, 16, 16)' && getComputedStyle(message).textShadow.includes('255, 255, 255'), '白色文档背景全窗深色字配白边');
assert(getComputedStyle(editor).color === getComputedStyle(message).color, '白底输入区使用深色字');
assert(getComputedStyle(rank).textShadow === 'none' && getComputedStyle(rank).color === 'rgb(103, 69, 0)', '浅色模式榜一独立配色');
const samples = () => videoTest.calls.filter(c => c.command === 'sample_background_grid').length;
const movingAt = samples();
const glassCalls = () => videoTest.calls.filter(c => c.command === 'set_danmaku_glass').length;
const beforeDrag = glassCalls();
async function dragAcross(background, color) {
  videoTest.setBackground(background);
  for (let i = 0; i < 8; i++) {
    await videoTest.emit('tauri://move', {x: i * 10, y: 0});
    assert(liveWindow.hasAttribute('data-glass') && !liveWindow.hasAttribute('data-reading-veil'), '拖动时保留玻璃且不加遮罩');
    await new Promise(resolve => setTimeout(resolve, 30));
  }
  assert(getComputedStyle(message).color === color, '未松手时整条弹幕随背景换色');
  assert(getComputedStyle(editor).color === color, '拖动中的输入框继续跟随背景');
}
await dragAcross([12,15,23], 'rgb(255, 255, 255)');
await dragAcross([255,255,255], 'rgb(16, 16, 16)');
assert(samples() >= movingAt + 4, '连续移动期间持续取色');
assert(glassCalls() === beforeDrag, '拖动中不重置玻璃材质');
videoTest.setBackground([12,15,23]);
await videoTest.emit('tauri://move', {x: 90, y: 0});
await settle(); await settle();
assert([message,editor].every(e=>getComputedStyle(e).color==='rgb(255, 255, 255)'), '停稳时应用最终位置的字色');
const settledAt = samples();
await settle(); await settle(); await settle();
assert(samples() - settledAt <= 3, '停稳后恢复低频取色，采样次数 ' + (samples()-settledAt));
// 跨屏后布局仍为原来的 CSS 尺寸，ResizeObserver 不一定会触发。
const glassClips = () => videoTest.calls.filter(c => c.command === 'set_danmaku_glass_clip');
const syncBefore = glassClips().length;
const scaledSize = {width:575, height:800};
await videoTest.emit('tauri://scale-change', {scaleFactor:1.25, size:scaledSize});
await settle();
assert(glassClips().length > syncBefore && glassClips().at(-1).args.progress === 1, '缩放改变时用完整窗口重新裁剪');
const scaledCount = glassClips().length;
await videoTest.emit('tauri://resize', scaledSize);
await settle();
assert(glassClips().length > scaledCount && glassClips().at(-1).args.progress === 1, '原生窗口尺寸晚于缩放变化时仍会再次同步');
await videoTest.emit('danmaku-stealth', {label:'danmaku', enabled:true, visible:false});
await settle();
assert(!liveWindow.hasAttribute('data-glass'), '隐身时移除原生玻璃');
const pausedAt = samples();
const hiddenClips = glassClips().length;
await videoTest.emit('tauri://scale-change', {scaleFactor:1, size:{width:460,height:640}});
await videoTest.emit('tauri://resize', {width:460,height:640});
await settle(); await settle();
assert(glassClips().length === hiddenClips, '隐藏后跨屏不会恢复裁剪');
assert(samples() === pausedAt && !videoTest.calls.filter(c=>c.command==='set_danmaku_glass').at(-1).args.enabled, '隐身时停止采样并清除系统模糊');
await videoTest.emit('danmaku-stealth', {label:'danmaku', enabled:false, visible:true});
await settle(); await settle();
assert(samples() > pausedAt, '重新出现时立即恢复采样');
const dock = phase => videoTest.emit('dock-changed', {label:'danmaku', side:'right', phase});
await dock('collapsed'); await settle();
assert(!document.querySelector('main[data-glass]') && document.querySelector('.danmaku-dock-bar'), '贴边收起后只保留收缩条');
const beginOpen = videoTest.calls.length;
await dock('expanded'); await settle(); await settle(); await settle(); await settle();
const opening = videoTest.calls.slice(beginOpen);
const clips = opening.filter(c=>c.command==='set_danmaku_glass_clip').map(c=>c.args);
const material = opening.findIndex(c=>c.command==='set_danmaku_glass' && c.args.enabled);
const expand = opening.findIndex(c=>c.command==='dock_apply_expand');
assert(opening.findIndex(c=>c.command==='set_danmaku_glass_clip') < material && material < expand, '先隐藏整窗，再启用材质，最后扩窗');
assert(clips[0].progress===0 && clips.at(-1).progress===1 && clips.at(-1).radius===8*devicePixelRatio, '展开从零到完整圆角轮廓');
assert(opening.findIndex(c=>c.command==='sample_background_grid') > expand, '仅对放大后的窗口取色');
assert(document.querySelector('main[data-glass]').style.visibility !== 'hidden', '展开后内容可见');
const startClose = videoTest.calls.length;
await dock('collapsing'); await settle(); await settle(); await settle();
const closing = videoTest.calls.slice(startClose);
assert(closing.filter(c=>c.command==='set_danmaku_glass_clip').at(-1).args.progress === 0 && closing.some(c=>c.command==='dock_collapse'), '收回完成时轮廓归零并通知原生窗');
await dock('collapsed'); await settle(); await dock('normal'); await settle();
patchSettings({appearance: settings.appearance});
await settle();
assert(document.body.textContent.includes('进场观众') && !document.body.textContent.includes('在线榜'), '活动栏仅展示进场/点赞动态，不展示在线榜');
const giftTab = button('礼物');
assert(giftTab, '窄窗口提供礼物栏切换按钮');
giftTab.click(); await settle();
assert(document.body.textContent.includes('直播醒目留言回归'), '礼物栏切换后继续接收醒目留言');
const danmakuTab = button('弹幕');
assert(danmakuTab, '窄窗口提供弹幕栏切换按钮');
danmakuTab.click(); await settle();
const aiTab = button('AI');
assert(aiTab, '窄窗口提供 AI Tab');
aiTab.click(); await settle();
assert(document.body.textContent.includes('AI 实时解读'), 'AI Tab 展示解读');
const aiEditor = document.querySelector('textarea[aria-label="向 AI 提问"]');
assert(aiEditor && !document.querySelector('textarea[aria-label="发送直播弹幕"]'), 'AI 页输入框仅用于提问');
const sentBeforeAsk = videoTest.calls.filter(c => c.command === 'send_danmaku').length;
const ask = async (text) => {
  Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(aiEditor, text);
  aiEditor.dispatchEvent(new Event('input', {bubbles:true}));
  aiEditor.dispatchEvent(new KeyboardEvent('keydown', {key:'Enter',bubbles:true,cancelable:true}));
  await settle();
};
await ask('刚才发生了什么？');
assert(document.body.textContent.includes('本轮观众正在讨论比赛阵容。'), 'AI 回答与问题一同显示');
await ask('他们支持谁？');
const followUp = videoTest.calls.filter(c => c.command === 'ai_ask').at(-1).args;
assert(followUp.roomId === 1001 && followUp.history[0].question === '刚才发生了什么？' && followUp.history[0].answer.includes('比赛阵容'), '追问附带同房前一轮问答');
assert(videoTest.calls.filter(c => c.command === 'send_danmaku').length === sentBeforeAsk, 'AI 提问没有发送到直播间');
const backToDanmakuTab = button('弹幕');
assert(backToDanmakuTab, 'AI 视图保留切换回弹幕的 Tab');
backToDanmakuTab.click(); await settle();
const statusButton = document.querySelector('button[title="状态信息"]');
assert(statusButton, '右上角提供合并状态信息按钮');
assert(!document.querySelector('.danmaku-window-status-popup.is-open'), '合并状态信息默认收起');
assert(giftTab.title.includes('30') && danmakuTab.textContent === '1', '窄窗页签在提示与图标上显示营收和弹幕数');
assert(document.querySelector('.danmaku-window-audio span[title="在线人数"]'), '在线人数默认单独显示（无数据保留占位）');
statusButton.click(); await settle();
const statusPopup = document.querySelector('.danmaku-window-status-popup.is-open');
assert(statusPopup, '点击状态信息按钮展开合并面板');
const statusRows = [...statusPopup.querySelectorAll('.danmaku-window-status-row')];
assert(statusRows.length === 4, '默认合并 4 项（在线人数与开播时长单独显示）');
const scRow = statusRows.find((row) => row.textContent.includes('醒目留言'));
assert(scRow && scRow.querySelector('.danmaku-window-status-value').textContent === '1', '醒目留言数在合并面板填入数据');
const durationStatRow = document.querySelector('.danmaku-window-audio span[title="开播时长"]');
assert(durationStatRow && durationStatRow.textContent === '', '无数据项保留展示且置空');
statusButton.click(); await settle();
assert(!document.querySelector('.danmaku-window-status-popup.is-open'), '再次点击收起合并面板');
document.querySelector('button[title="快捷键"]').click(); await settle();
const shortcutsPanel = document.querySelector('[role="dialog"][aria-label="快捷键"]');
assert(shortcutsPanel, '直播窗提供快捷键查看入口');
assert(shortcutsPanel.textContent.includes('仅查看') && shortcutsPanel.querySelectorAll('button').length === 1, '快捷键面板只读：仅保留关闭按钮');
assert(!shortcutsPanel.querySelector('input, textarea, select'), '快捷键面板没有编辑控件');
for (const combo of ['Ctrl+Alt+D', 'Ctrl+Alt+B', '未设置', 'Ctrl+=', 'Ctrl+-', 'Ctrl+0', 'Enter / Esc / Alt+↑ / Alt+↓', 'Ctrl + 滚轮']) {
  assert(shortcutsPanel.textContent.includes(combo), '快捷键面板展示当前配置：' + combo);
}
const shortcutsBody = shortcutsPanel.querySelector('.panel-body');
assert(shortcutsBody.scrollWidth <= shortcutsBody.clientWidth + 1, '快捷键面板在窄窗不横向溢出');
const shortcutStore = videoTest.settingsStore.getState();
shortcutStore.patchSettings({shortcuts: {...shortcutStore.settings.shortcuts, toggleAudio: 'Ctrl+Alt+A', uiZoomIn: null}}); await settle();
assert(shortcutsPanel.textContent.includes('Ctrl+Alt+A') && !shortcutsPanel.textContent.includes('Ctrl+='), '快捷键面板实时反映当前配置');
shortcutStore.patchSettings({shortcuts: {...shortcutStore.settings.shortcuts}}); await settle();
document.querySelector('button[title="快捷键"]').click(); await settle();
assert(!document.querySelector('[role="dialog"][aria-label="快捷键"]'), '再次点击收起快捷键面板');
'@
    Assert-Page @'
const snapshotCount = () => videoTest.calls.filter(c => c.command === 'capture_live_snapshot').length;
assert(snapshotCount() === 0, '进入房间不自动抓帧');
button('查看直播画面').click(); await settle(); await settle();
const preview = document.querySelector('[role="dialog"] img');
assert(preview?.naturalWidth === 640 && preview.naturalHeight === 360, '展示已解码的直播快照');
assert(!videoTest.calls.some(c => c.command === 'copy_live_snapshot'), '仅预览时不写入剪贴板');
button('刷新画面').click(); await settle(); await settle();
document.querySelector('[role="dialog"] .panel-btn-primary').click(); await settle();
const copied = videoTest.calls.find(c => c.command === 'copy_live_snapshot');
assert(copied.args.imageBase64 === preview.src.split(',')[1] && snapshotCount() === 2, '复制显示中的原图，避免额外抓帧');
button('关闭').click(); await settle();
assert(!document.querySelector('[role="dialog"] img'), '关闭快照后恢复直播页');
'@
    Invoke-Browser set viewport 720 640
    Assert-Page @'
await settle();
assert(document.body.textContent.includes('直播消息接入回归') && document.body.textContent.includes('直播醒目留言回归'), '宽窗口同时显示弹幕列与礼物列');
assert(!button('礼物'), '宽窗口隐藏切换按钮');
assert(document.querySelector('.danmaku-window-audio span[title="营收总数"]').textContent.includes('30'), '宽窗单独显示营收总数');
'@
    Invoke-Browser set viewport 460 640
    Assert-Page @'
await settle();
button('静音').click(); await settle(); assert(button('取消静音'), '共享音量栏支持直播静音');
button('取消静音').click(); await settle(); assert(button('静音'), '直播解除静音');
document.querySelector('button[title="设置"]').click(); await settle();
assert(document.querySelector('.danmaku-window-appearance') && button('主题'), '直播页复用同一外观设置组件');
assert(document.body.textContent.includes('实时字幕') && document.body.textContent.includes('吸附动画'), '直播专属设置继续可用');
assert(button('收起功能栏') && document.querySelector('button[title="设置"]'), '打开设置面板期间功能栏保持展开');
document.querySelector('button[title="设置"]').click(); await settle();
assert(button('收起功能栏') && document.querySelector('button[title="设置"]'), '关闭设置面板后功能栏仍保持展开');
'@
    Invoke-Browser fill 'textarea[aria-label="发送直播弹幕"]' '直播发送回归'
    Assert-Page @'
const input = document.querySelector('textarea[aria-label="发送直播弹幕"]');
const count = videoTest.calls.filter(({command}) => command === 'send_danmaku').length;
input.dispatchEvent(new CompositionEvent('compositionstart', {bubbles:true}));
input.dispatchEvent(new KeyboardEvent('keydown', {key:'Enter',isComposing:true,bubbles:true,cancelable:true}));
input.dispatchEvent(new CompositionEvent('compositionend', {bubbles:true}));
assert(videoTest.calls.filter(({command}) => command === 'send_danmaku').length === count, '共享输入组件保护直播输入法确认');
const confirm = new KeyboardEvent('keydown', {key:'Enter',isComposing:true,bubbles:true,cancelable:true});
input.dispatchEvent(confirm);
assert(!confirm.defaultPrevented, '输入法确认保留原生选词行为');
await settle();
'@
    Invoke-Browser press Enter
    Assert-Page @'
await settle();
assert(videoTest.calls.some(({command,args}) => command === 'send_danmaku' && args.roomId === 1001 && args.msg === '直播发送回归'), '共享输入框仍走直播发送接口');
assert(document.querySelector('textarea[aria-label="发送直播弹幕"]').value === '', '直播发送成功清空输入');
assert(button('收起功能栏') && document.querySelector('button[title="设置"]'), '发送弹幕后功能栏保持展开');
button('锁定位置').click(); await settle();
const before = videoTest.calls.filter(({command}) => command === 'plugin:window|start_dragging').length;
document.querySelector('.danmaku-window-titlebar > span').dispatchEvent(new MouseEvent('mousedown', {bubbles:true,button:0})); await settle();
assert(videoTest.calls.filter(({command}) => command === 'plugin:window|start_dragging').length === before, '直播位置锁定适配器生效');
button('解锁位置').click(); await settle();
document.querySelector('.danmaku-window-titlebar > span').dispatchEvent(new MouseEvent('mousedown', {bubbles:true,button:0})); await settle();
assert(videoTest.calls.filter(({command}) => command === 'plugin:window|start_dragging').length === before + 1, '直播拖动仍调用原生窗口');
const livePlayer = document.querySelector('audio');
const beforeCaption = videoTest.settingsStore.getState().settings.stt;
videoTest.settingsStore.getState().patchSettings({stt:{...beforeCaption, enabled:true, syncDelayMs:0}});
await settle();
await videoTest.emit('stt-transcript', {epoch:41, audioTsMs:0, isFinal:false, text:'识别中的临时文本'});
await settle();
assert(!document.body.textContent.includes('识别中的临时文本'), '中间识别结果不上屏');
await videoTest.emit('stt-transcript', {epoch:41, audioTsMs:900, isFinal:true, text:'字幕独立更新'});
await settle();
assert(document.body.textContent.includes('字幕独立更新'), '整句定稿直接上屏');
await videoTest.emit('stt-transcript', {epoch:40, audioTsMs:500, isFinal:true, text:'上一条音频流的迟到字幕'});
await settle();
assert(document.body.textContent.includes('字幕独立更新') && !document.body.textContent.includes('上一条音频流的迟到字幕'), '重连前的字幕不能覆盖新时间轴');
button('仅输入框模式').click(); await settle();
assert(document.querySelector('input[aria-label="发送直播弹幕"]') && !document.querySelector('.danmaku-window-titlebar'), '直播紧凑模式由原生事件切换');
await videoTest.emit('danmaku-input-only', false); await settle();
assert(document.querySelector('.danmaku-window-titlebar'), '恢复直播完整窗口');
assert(document.querySelector('audio') === livePlayer && document.querySelectorAll('audio').length === 1 && document.body.textContent.includes('字幕独立更新'), '紧凑切换保留同一播放器和当前字幕');
videoTest.settingsStore.getState().patchSettings({stt:{...beforeCaption, enabled:true, modelId:'other-model'}});
await settle();
assert(!document.body.textContent.includes('字幕独立更新'), '切模型时清除旧句和排队字幕');
await videoTest.emit('stt-transcript', {epoch:42, audioTsMs:10000, isFinal:true, text:'♪ 歌声定稿 ♪'});
await settle();
assert(document.body.textContent.includes('♪ 歌声定稿 ♪'), '用户看到带有歌声标记的定稿');
const { setDanmakuPlayback } = await import('/stores/danmaku-store.ts');
let playhead = 0, paused = true;
Object.defineProperties(livePlayer, {
  currentTime: {configurable:true, get:()=>playhead},
  paused: {configurable:true, get:()=>paused},
  buffered: {configurable:true, get:()=>({length:1, start:()=>0, end:()=>2})},
});
setDanmakuPlayback(livePlayer);
const incoming = (id) => videoTest.emit('danmaku-received', {id,roomId:1001,type:'danmaku',uid:15,username:'测试',content:id,timestamp:Date.now()});
await incoming('随声音出现的弹幕');
await videoTest.emit('stt-transcript', {epoch:43,audioTsMs:3700,startMs:2000,endMs:3400,fromStreamStart:true,isFinal:true,text:'随声音出现的字幕'});
const has = text => document.body.textContent.includes(text);
await settle(); await settle();
assert(!has('随声音出现的弹幕') && !has('随声音出现的字幕'), '预缓冲期间弹幕和字幕一起等待');
paused=false; playhead=1.8;
await settle();
assert(!has('随声音出现的弹幕') && !has('随声音出现的字幕'), '播放时间未到时不提前显示');
playhead=2.05;
await settle(); await settle();
assert(has('随声音出现的弹幕') && has('随声音出现的字幕'), '音频到达句首时同时显示弹幕和定稿');
const emitCue = (text, startMs, endMs, audioTsMs = endMs) => videoTest.emit('stt-transcript', {
  epoch:44, audioTsMs, startMs, endMs, fromStreamStart:true, isFinal:true, text
});
await emitCue('我们正在查询', 2100, 3800, 4800);
await emitCue('数据库里的记录', 3840, 5160);
playhead=3.7; await settle();
assert(has('我们正在查询') && !has('数据库里的记录'), '长句的下一段要等到对应音频');
playhead=3.9; await settle();
assert(has('我们正在查询数据库里的记录'), '相邻短语同屏显示，保留长句上下文');
playhead=5.9;
await emitCue('到了', 5220, 5650); await settle();
assert(has('到了') && !has('数据库里的记录'), '晚到的短句可以上屏，停顿收尾后另起一句');
paused=true;
await incoming('退出同步后释放');
await settle(); await settle();
assert(!has('退出同步后释放'), '暂停播放时弹幕也暂停');
setDanmakuPlayback(null);
for (const prop of ['currentTime','paused','buffered']) delete livePlayer[prop];
await settle(); await settle();
assert(has('退出同步后释放'), '低延迟模式立即释放待显示弹幕');
videoTest.settingsStore.getState().patchSettings({stt:beforeCaption}); await settle();
assert(!has('到了'), '关闭字幕后移除文字层');
const settings = videoTest.settingsStore.getState().settings;
assert(settings.appearance.danmakuWindow.functionBarExpanded === true, '功能栏展开状态贯穿其他操作');
document.querySelector('button[title="收起功能栏"]').click(); await settle();
assert(button('展开功能栏') && !document.querySelector('button[title="设置"]'), '只有点击收起按钮才折叠功能栏');
assert(videoTest.settingsStore.getState().settings.appearance.danmakuWindow.functionBarExpanded === false, '收起状态写入设置');
assert(videoTest.calls.filter(c => c.command === 'update_settings').at(-1).args.settings.appearance.danmakuWindow.functionBarExpanded === false, '收起状态持久化到设置');
button('展开功能栏').click(); await settle();
assert(button('收起功能栏') && document.querySelector('button[title="设置"]'), '再次点击展开按钮恢复功能栏');
assert(videoTest.calls.filter(c => c.command === 'update_settings').at(-1).args.settings.appearance.danmakuWindow.functionBarExpanded === true, '再次展开状态持久化到设置');
videoTest.settingsStore.getState().patchSettings({appearance:{...settings.appearance,titleBarButtons:{...settings.appearance.titleBarButtons,pin:false}}}); await settle();
assert(!document.querySelector('.danmaku-window-titlebar button[aria-label="取消置顶"]'), '直播标题栏同步公共显隐设置');
videoTest.settingsStore.getState().setSettings(settings); await settle();
await videoTest.emit('global-shortcut-action', 'playAudio');
await settle();
assert(videoTest.calls.some(c => c.command === 'get_audio_stream_url' && c.args.roomId === 1001), '直播播放器响应全局播放指令');
videoTest.delayEmotes();
document.querySelector('button[title="表情"]').click();
await settle();
assert(videoTest.calls.some(c => c.command === 'get_emoticons' && c.args.roomId === 1001), '按当前房间拉取表情');
document.querySelector('button[title="表情"]').click(); await settle();
document.querySelector('button[title="切换直播间"]').click(); await settle();
const next = [...document.querySelectorAll('button')].find((item) => item.textContent.includes('测试主播乙'));
assert(next, '直播房间切换器仍列出开播房间'); next.click(); await settle();
assert(document.querySelector('.danmaku-window-titlebar').textContent.includes('测试主播乙'), '房间切换沿用原地路由和窗口');
assert(videoTest.calls.some(({command,args}) => command === 'connect_danmaku_stream' && args.roomId === 1002), '切房仍接入新直播流');
assert(!document.body.textContent.includes('直播消息接入回归'), '切房清理旧房间弹幕');
videoTest.failAudio(); await settle();
assert(button('播放音频') && !button('播放音频').disabled && !document.querySelector('[title="旧房间音频连接超时"]'), '切房后忽略上一房间的音频错误');
videoTest.unblockEmotes();
document.querySelector('button[title="表情"]').click(); await settle();
assert(document.querySelector('button[title="包-1002-test"]') && !document.querySelector('button[title="包-1001-test"]'), '旧房间迟到响应不会覆盖新房间表情');
videoTest.setAccount('second'); await settle();
assert(document.querySelector('button[title="包-1002-second"]') && !document.querySelector('button[title="包-1002-test"]'), '表情按发送账号隔离');
document.querySelector('button[title="表情"]').click(); await settle();
videoTest.setAnonymous(true); await settle();
assert(document.querySelector('textarea[aria-label="发送直播弹幕"]').disabled, '直播匿名模式禁发');
button('退出直播间').click(); await settle();
assert(videoTest.calls.some(({command}) => command === 'disconnect_danmaku_stream') && videoTest.calls.some(({command,args}) => command === 'exit_room' && args.roomId === 1002), '退出仍走直播断连与恢复主窗流程');
'@
    Invoke-Browser open "$fixtureUrl`?surface=settings"
    Invoke-Browser set viewport 960 680
    Invoke-Browser wait '.settings-nav-item'
    Assert-Page @'
const action = (label) => [...document.querySelectorAll('button')].find(el => el.textContent.trim() === label);
const switchTo = async (name) => {
  const row = [...document.querySelectorAll('button')].find(el => el.textContent.includes(name));
  assert(row, '缺少可选模式 ' + name);
  row.click();
  await settle();
};
await settle();
action('音频').dispatchEvent(new MouseEvent('mousedown', { bubbles: true, button: 0 })); await settle();
action('管理模型').click(); await settle();
assert(['综合模式','中文增强模式','低占用模式'].every(name => document.body.textContent.includes(name)), '三种模式均可用');
assert(!document.body.textContent.includes('legacy-other') && !action('配置热词'), '隐藏其他本地模型和非中文增强模式的热词入口');
await switchTo('中文增强模式');
action('配置热词').click(); await settle();
const edit = async (value) => {
  const input = document.querySelector('textarea[aria-label="自定义热词"]');
  Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype,'value').set.call(input, value);
  input.dispatchEvent(new Event('input', { bubbles: true })); await settle();
};
await edit('铃鹿,不支持');
assert(action('保存热词').disabled && document.querySelector('[role="alert"]').textContent.includes('不支持'), '按词表校验');
await edit('铃鹿卷卷，铃鹿卷卷 上舰\n卷卷');
action('保存热词').click(); await settle();
const saved = videoTest.calls.filter(c => c.command === 'update_settings').at(-1).args.settings.stt;
assert(saved.modelId === 'x-asr' && saved.xAsrHotwords.join('/') === '铃鹿卷卷/卷卷', '热词去重并过滤内置词');
await switchTo('低占用模式');
assert(!action('配置热词'), '低占用模式没有热词入口');
await switchTo('中文增强模式');
action('配置热词').click(); await settle();
assert(document.querySelector('textarea').value === '铃鹿卷卷\n卷卷', '切回后保留自定义热词');
await edit('');
action('保存热词').click(); await settle();
assert(!videoTest.settingsStore.getState().settings.stt.xAsrHotwords.length, '可清空自定义热词');
'@
    Invoke-Browser open "$fixtureUrl`?surface=main"
    Invoke-Browser set viewport 960 680
    Invoke-Browser wait 'button[title="在独立窗口中查看字幕与弹幕"]'
    Invoke-Browser click 'button[title="在独立窗口中查看字幕与弹幕"]'
    Assert-Page @'
await settle();
assert(videoTest.calls.some(({command}) => command === 'publish_video_playback'), '主窗口发布状态');
assert(videoTest.calls.some(({command}) => command === 'open_video_danmaku_window'), '视频页右侧入口');
const useVideoAudioStore = videoTest.player;
await videoTest.emit('video-playback-control', {bvid:'BVtest1',cid:101,control:{action:'seek',value:45}}); await settle();
assert(useVideoAudioStore.getState().currentTime === 45, '主窗口接收弹幕窗口控制');
await videoTest.emit('video-playback-control', {bvid:'BVtest1',cid:102,control:{action:'seek',value:99}}); await settle();
assert(useVideoAudioStore.getState().currentTime === 45, '过期分 P 请求不改变当前音轨');
useVideoAudioStore.setState({playTrackAt: async (index) => useVideoAudioStore.setState({index})});
const tracks = videoTest.calls.filter(({command}) => command === 'publish_video_playback').at(-1).args.snapshot.tracks;
await videoTest.emit('video-playback-control', {bvid:'BVtest1',cid:101,control:{action:'selectTrack',value:tracks[1].key}}); await settle();
assert(useVideoAudioStore.getState().index === 1, '按稳定曲目 key 切换队列条目');
await videoTest.emit('danmaku-entered', 0); await settle();
assert(videoTest.calls.some(({command,args}) => command === 'close_video_danmaku_window' && args.restoreMain === false), '进入直播时关闭视频窗口且保持直播窗口前台');
'@
    Write-Output '直播与视频共享弹幕窗口回归通过'
} finally {
    Invoke-Browser close
}
