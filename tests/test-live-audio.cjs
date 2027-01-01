// 用实际的 React 生命周期测试直播播放器。只模拟 IPC、音频硬件和 FLV 解码。
const assert = require("node:assert/strict");
const { readFileSync } = require("node:fs");
const { join } = require("node:path");
const { test } = require("node:test");
const { compileFunction } = require("node:vm");
const ts = require("typescript");
const React = require("react");
const { createRoot } = require("react-dom/client");
const { act, createElement } = React;

// 项目没有 JS 测试打包器。用已安装的 TypeScript 加载源文件，显式注入外部依赖。
function loadHook(name, dependencies) {
  const filename = join(__dirname, "../src/hooks", name + ".ts");
  const { outputText } = ts.transpileModule(readFileSync(filename, "utf8"), {
    compilerOptions: {
      esModuleInterop: true, target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.CommonJS,
    },
  });
  const exports = {};
  compileFunction(outputText, ["require", "exports"], { filename })(id => {
    assert.ok(dependencies[id], "缺少测试依赖 " + id);
    return dependencies[id];
  }, exports);
  return exports;
}

test("切房立即停止旧直播流，只有最后一次选择能播放", async t => {
  global.IS_REACT_ACT_ENVIRONMENT = true;
  // 组件只运行 hook，不渲染 DOM 节点。
  global.window = { addEventListener() {}, removeEventListener() {}, HTMLIFrameElement: class {} };
  const root = createRoot({
    nodeType: 1, tagName: "DIV", addEventListener() {},
    ownerDocument: { nodeType: 9, defaultView: window, addEventListener() {} },
  });
  t.after(async () => {
    await act(async () => root.unmount());
    delete global.window;
    delete global.IS_REACT_ACT_ENVIRONMENT;
  });

  const trace = [];
  const events = {};
  const audio = { pause() {}, buffered: { length: 0 }, currentTime: 0, addEventListener() {} };
  const settings = {
    audio: { autoPlay: false, defaultVolume: 80, muted: false }, stt: { enabled: false },
  };
  const store = { settings, sttAvailable: true };
  let pending, player, view;
  function delayNextRequest() {
    let release;
    pending = new Promise(resolve => { release = resolve; });
    return release;
  }
  const room = {
    async getAudioStreamUrl(id) {
      trace.push("request:" + id);
      const gate = pending;
      pending = undefined;
      await gate;
      return { proxyUrl: "fixture-" + id };
    },
    async clearAudioStream() { trace.push("clear"); },
  };
  const stt = { async start() { trace.push("stt"); }, async stop() {} };
  const dependencies = {
    react: React,
    "@/i18n": { i18n: { t: id => id }, useTranslation: () => ({ t: id => id }) },
    "@/hooks/useTauriEvent": { useTauriEvent: (name, fn) => { events[name] = fn; } },
    "@/lib/audio-output": { applyAudioOutputDevice: async () => {}, readAudioOutputTopology: async () => null },
    "@/lib/tauri": { tauriCommands: { room, stt } },
    "@/stores/settings-store": {
      useSettingsStore: Object.assign(selector => selector(store), {
        getState: () => store, subscribe: () => () => {},
      }),
    },
    "@/stores/danmaku-store": { setDanmakuPlayback() {}, useDanmakuStore: () => 0 },
    "mpegts.js": {
      isSupported: () => true, Events: { ERROR: "error", LOADING_COMPLETE: "done" },
      createPlayer({ url }) {
        player = {
          on(name, fn) { this[name] = fn; },
          attachMediaElement() {}, load() {}, pause() {},
          async play() { trace.push("play:" + url); },
          destroy() { trace.push("destroy:" + url); },
        };
        return player;
      },
    },
  };
  dependencies["@/hooks/useAudioPlayer"] = loadHook("useAudioPlayer", dependencies);
  const { useLivePlayback } = loadHook("useLivePlayback", dependencies);
  function Live({ id }) {
    view = useLivePlayback(id);
    view.audioRef.current = audio;
    return null;
  }
  const enter = id => act(async () => {
    root.render(createElement(React.StrictMode, null, createElement(Live, { id })));
  });
  const shortcut = action => act(async () => events["global-shortcut-action"](action));

  await enter(1001);
  assert.deepEqual(trace, []);
  await shortcut("playAudio");
  assert.equal(trace.at(-1), "play:fixture-1001");
  const previous = player;
  trace.length = 0;
  const release = delayNextRequest();
  await enter(1002);
  assert.deepEqual(trace, ["destroy:fixture-1001", "request:1002"]);
  await enter(1001);
  assert.deepEqual(trace.slice(-2), ["request:1001", "play:fixture-1001"]);
  await act(async () => { release(); previous.done(); });
  assert.ok(!trace.includes("play:fixture-1002"));
  assert.equal(view.audio.playing, true);

  const finish = delayNextRequest();
  await enter(1002);
  assert.equal(view.audio.cancelLoadingLabel, "stopAudio");
  await act(async () => view.audio.onTogglePlay());
  await act(async () => finish());
  assert.equal(trace.at(-1), "clear");
  assert.equal(view.audio.playing, false);
  trace.length = 0;
  await enter(1001);
  assert.deepEqual(trace, []);

  settings.audio.autoPlay = true;
  await enter(1001);
  trace.length = 0;
  await enter(1002);
  assert.deepEqual(trace, ["destroy:fixture-1001", "request:1002", "play:fixture-1002"]);
  settings.stt.enabled = true;
  await enter(1001);
  assert.equal(trace.at(-1), "stt");
  assert.equal(view.audio.loading, true);
  settings.stt.enabled = false;
  await enter(1002);
  assert.equal(trace.at(-1), "play:fixture-1002");
  assert.equal(view.audio.playing, true);
});
