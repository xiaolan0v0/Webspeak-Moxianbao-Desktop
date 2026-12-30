// YSUMCL desktop-lyrics/toolbar.ts, compiled offline. No account or IPC code.
export function createLyricsToolbar(host, css, words, desktop, initialSize, onStyle, action) {
    const root = host.attachShadow({ mode: 'open' });
    const sheet = document.createElement('style');
    sheet.textContent = css;
    root.append(sheet);
    const bindings = [];
    function bind(key, write) {
        const refresh = () => write(words[key]);
        bindings.push(refresh);
        refresh();
    }
    function caption(el, key) {
        // Update only the text node so icons, switches and focused inputs survive a language change.
        const text = document.createTextNode('');
        el.append(text);
        bind(key, (value) => (text.data = value));
    }
    function label(el, key, tooltip = false) {
        bind(key, (value) => {
            el.setAttribute('aria-label', value);
            if (tooltip)
                el.title = value;
        });
    }
    const make = (parent, className, key) => {
        const el = document.createElement('div');
        el.className = className;
        if (key)
            caption(el, key);
        parent.appendChild(el);
        return el;
    };
    const icons = {
        web: '<circle cx="12" cy="12" r="10"/><path d="M2 12h20M12 2a15 15 0 0 1 0 20 15 15 0 0 1 0-20"/>',
        desktop: '<rect x="2" y="3" width="20" height="14" rx="2"/><path d="M8 21h8M12 17v4"/>',
        settings: '<circle cx="12" cy="12" r="3"/><path d="M10 2h4l.8 2.6 2 .9 2.5-1.1 2.2 3.7-2.1 2V14l2.1 2-2.2 3.7-2.5-1.1-2 .9L14 22h-4l-.8-2.5-2-.9-2.5 1.1L2.5 16l2.1-2v-3.9l-2.1-2 2.2-3.7 2.5 1.1 2-.9Z"/>',
        lock: '<rect x="4" y="10" width="16" height="12" rx="2"/><path d="M7 10V7a5 5 0 0 1 10 0v3"/>',
        close: '<path d="M6 6l12 12M6 18 18 6"/>',
        reset: '<path d="M3 4v6h6M3 10a9 9 0 1 1 2 8"/>',
    };
    function icon(key) {
        const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
        svg.setAttribute('viewBox', '0 0 24 24');
        svg.setAttribute('aria-hidden', 'true');
        svg.innerHTML = icons[key];
        return svg;
    }
    function button(parent, key, text, click, image) {
        const b = document.createElement('button');
        b.type = 'button';
        if (key)
            label(b, key, true);
        if (typeof text === 'string')
            b.textContent = text;
        else if (key)
            caption(b, key);
        if (image)
            b.prepend(icon(image));
        // Pointer clicks must not pin the hover toolbar through :focus-within.
        b.onmousedown = (event) => {
            if (event.button !== 0)
                return;
            event.preventDefault();
            if (root.activeElement instanceof HTMLElement)
                root.activeElement.blur();
        };
        b.onclick = click;
        parent.append(b);
        return b;
    }
    const key = desktop ? 'ysumc.lyrics.style' : 'ysumc_float_appearance';
    const defaults = {
        size: desktop ? 36 : 18,
        color: desktop || document.documentElement.dataset.ysumcTheme?.endsWith('-dark')
            ? '#ffffff'
            : '#141a26',
        opacity: 100,
        blur: 0,
        shadow: desktop ? 85 : 35,
        font: 'sans',
        stroke: desktop,
    };
    const min = desktop ? 18 : 14, max = desktop ? 56 : 40, step = desktop ? 2 : 1;
    let style = { ...defaults, size: initialSize };
    try {
        const saved = JSON.parse(localStorage.getItem(key) || '{}');
        if (Number.isFinite(saved.size))
            style.size = Math.min(max, Math.max(min, saved.size));
        if (Number.isFinite(saved.opacity))
            style.opacity = Math.min(100, Math.max(20, saved.opacity));
        if ([0, 1, 2].includes(saved.blur))
            style.blur = saved.blur;
        if (Number.isFinite(saved.shadow))
            style.shadow = Math.min(100, Math.max(0, saved.shadow));
        if (/^#[0-9a-f]{6}$/i.test(saved.color))
            style.color = saved.color;
        if (['sans', 'serif', 'rounded'].includes(saved.font))
            style.font = saved.font;
        if (typeof saved.stroke === 'boolean')
            style.stroke = saved.stroke;
    }
    catch {
        /* Storage may be unavailable in an embedded browser. */
    }
    const bar = make(root, 'bar');
    bar.setAttribute('role', 'toolbar');
    label(bar, 'settings');
    bar.setAttribute('aria-orientation', 'vertical');
    const panel = make(root, 'panel');
    panel.hidden = true;
    panel.setAttribute('role', 'group');
    label(panel, 'settings');
    const gear = button(bar, 'settings', '', () => setPanel(panel.hidden), 'settings');
    gear.setAttribute('aria-expanded', 'false');
    button(bar, 'close', '', () => action('close'), 'close').className = 'close';
    button(bar, 'lock', '', () => {
        setPanel(false);
        action('lock');
    }, 'lock');
    const heading = make(panel, 'heading', 'settings');
    button(heading, 'reset', true, () => change(defaults), 'reset');
    const modes = make(panel, 'seg modes');
    for (const mode of ['web', 'desktop']) {
        const b = button(modes, mode, true, () => {
            if ((mode === 'desktop') !== desktop)
                action(mode);
        }, mode);
        b.setAttribute('aria-pressed', String((mode === 'desktop') === desktop));
    }
    const sizes = make(make(panel, 'row', 'size'), 'seg size');
    const smaller = button(sizes, 'smaller', 'A−', () => change({ size: Math.max(min, style.size - step) }));
    const size = make(sizes, 'value');
    const bigger = button(sizes, 'bigger', 'A+', () => change({ size: Math.min(max, style.size + step) }));
    const lineRow = make(panel, 'row');
    const lines = make(lineRow, 'seg lines');
    const single = button(lines, 'single', true, () => {
        if (single.getAttribute('aria-pressed') !== 'true')
            action('dual');
    });
    const dual = button(lines, 'dual', true, () => {
        if (dual.getAttribute('aria-pressed') !== 'true')
            action('dual');
    });
    const trans = button(lineRow, 'bilingual', true, () => action('translate'));
    trans.setAttribute('role', 'switch');
    trans.className = 'translate';
    make(trans, 'switch');
    const fonts = make(make(panel, 'row', 'font'), 'seg');
    const fontKeys = ['sans', 'serif', 'rounded'];
    const fontButtons = fontKeys.map((font) => button(fonts, font, true, () => change({ font })));
    const colors = make(make(panel, 'row', 'color'), 'colors');
    const swatches = ['#ffffff', '#ffdd78', '#ffacc5', '#91d6ff', '#93ead9', '#141a26'].map((color) => {
        const b = button(colors, null, '', () => change({ color }));
        b.title = color;
        b.setAttribute('aria-label', color);
        b.style.backgroundColor = color;
        return b;
    });
    function input(parent, type, key) {
        const el = document.createElement('input');
        el.type = type;
        label(el, key, true);
        parent.append(el);
        return el;
    }
    const picker = input(make(colors, 'custom'), 'color', 'color');
    picker.oninput = () => change({ color: picker.value });
    function slider(field, min) {
        const row = make(panel, 'row', field);
        const range = input(row, 'range', field);
        range.min = String(min);
        range.max = '100';
        range.step = '5';
        range.oninput = () => change({ [field]: range.valueAsNumber });
        const value = make(row, 'value');
        return () => {
            range.value = String(style[field]);
            value.textContent = style[field] + '%';
        };
    }
    const renderOpacity = slider('opacity', 20);
    const renderShadow = slider('shadow', 0);
    const blur = make(make(panel, 'row', 'blur'), 'seg');
    blur.setAttribute('role', 'group');
    label(blur, 'blur');
    const levels = ['off', 'light', 'strong'].map((level, index) => button(blur, level, true, () => change({ blur: index })));
    const stroke = button(make(panel, 'row', 'stroke'), 'stroke', '', () => change({ stroke: !style.stroke }));
    stroke.className = 'switch';
    stroke.setAttribute('role', 'switch');
    function change(patch) {
        style = { ...style, ...patch };
        try {
            localStorage.setItem(key, JSON.stringify(style));
        }
        catch {
            /* Keep the session value. */
        }
        render();
    }
    function render() {
        size.textContent = String(style.size);
        smaller.disabled = style.size <= min;
        bigger.disabled = style.size >= max;
        picker.value = style.color;
        swatches.forEach((b) => b.setAttribute('aria-pressed', String(b.title === style.color)));
        fontButtons.forEach((b, i) => b.setAttribute('aria-pressed', String(fontKeys[i] === style.font)));
        renderOpacity();
        renderShadow();
        levels.forEach((b, i) => b.setAttribute('aria-pressed', String(style.blur === i)));
        stroke.setAttribute('aria-checked', String(style.stroke));
        onStyle(style);
    }
    function reposition() {
        if (panel.hidden)
            return;
        const box = host.getBoundingClientRect();
        const height = panel.offsetHeight;
        const width = panel.offsetWidth;
        const above = box.top - height - 8;
        const below = box.bottom + 8;
        const beside = above < 8 && below + height > window.innerHeight - 8;
        const right = beside ? box.left - 8 : box.right;
        const x = Math.max(8, Math.min(right - width, window.innerWidth - width - 8));
        const y = beside ? (box.top + box.bottom - height) / 2 : above >= 8 ? above : below;
        panel.style.left = x - box.left + 'px';
        panel.style.top = Math.max(8, Math.min(y, window.innerHeight - height - 8)) - box.top + 'px';
    }
    function setPanel(open) {
        if (open === !panel.hidden)
            return;
        gear.setAttribute('aria-expanded', String(open));
        panel.hidden = !open;
        host.toggleAttribute('data-open', open);
        reposition();
        action(open ? 'expand' : 'collapse');
    }
    root.addEventListener('keydown', (e) => {
        if (e instanceof KeyboardEvent && e.key === 'Escape') {
            setPanel(false);
            gear.focus();
        }
    });
    function update(options, labels = words) {
        if (labels !== words &&
            Object.keys(labels).some((key) => labels[key] !== words[key])) {
            words = labels;
            for (const refresh of bindings)
                refresh();
            reposition();
        }
        modes.hidden = !options.canSwitch;
        single.setAttribute('aria-pressed', String(!options.dual));
        dual.setAttribute('aria-pressed', String(options.dual));
        trans.disabled = !options.dual;
        trans.setAttribute('aria-checked', String(options.dual && options.bilingual));
        if (options.locked)
            setPanel(false);
        host.inert = options.locked;
        host.hidden = desktop && options.locked;
    }
    render();
    return {
        update,
        reposition,
        closePanel: () => setPanel(false),
    };
}

export const words={
  "web": "网页",
  "desktop": "桌面",
  "settings": "歌词设置",
  "lock": "锁定并穿透鼠标",
  "close": "关闭悬浮歌词",
  "bigger": "放大字号",
  "smaller": "缩小字号",
  "font": "字体",
  "sans": "黑体",
  "serif": "宋体",
  "rounded": "圆体",
  "color": "颜色",
  "opacity": "不透明度",
  "blur": "背景模糊",
  "off": "关",
  "light": "轻",
  "strong": "强",
  "shadow": "文字阴影",
  "stroke": "描边",
  "bilingual": "显示译文",
  "size": "字号",
  "dual": "双行",
  "single": "单行",
  "drag": "拖动歌词",
  "reset": "恢复默认",
  "idle": "等待播放音乐"
}
export const css=":host {\n    --ink: #334159;\n    --blue: #2563eb;\n    --soft: #edf2f9;\n    --line: #dce4ef;\n    position: absolute;\n    inset: 0 8px 0 auto;\n    z-index: 2;\n    display: flex;\n    align-items: center;\n    font:\n        500 13px/1.35 'Microsoft YaHei UI',\n        'PingFang SC',\n        system-ui,\n        sans-serif;\n    color: var(--ink);\n    color-scheme: light;\n    cursor: default;\n    text-shadow: none;\n    text-align: left;\n    letter-spacing: 0;\n}\n:host([hidden]),\n[hidden] {\n    display: none !important;\n}\n* {\n    box-sizing: border-box;\n}\n.bar,\n.seg,\n.row,\n.heading,\n.colors,\nbutton {\n    display: flex;\n    align-items: center;\n    justify-content: center;\n    gap: 4px;\n}\n.bar {\n    flex-direction: column;\n    gap: 2px;\n}\nsvg {\n    width: 16px;\n    height: 16px;\n    fill: none;\n    stroke: currentColor;\n    stroke-linecap: round;\n    stroke-linejoin: round;\n    stroke-width: 1.8;\n    flex: none;\n}\nbutton {\n    border: 0;\n    padding: 0 6px;\n    height: 26px;\n    cursor: pointer;\n    font: inherit;\n    font-weight: 600;\n    white-space: nowrap;\n    color: inherit;\n    border-radius: 7px;\n    background: transparent;\n    transition:\n        background-color 0.14s ease,\n        opacity 0.14s ease;\n}\nbutton:hover:not(:disabled) {\n    background: var(--soft);\n}\n.bar button {\n    width: 30px;\n    height: 30px;\n    padding: 0;\n    border-radius: 50%;\n    color: var(--skin-ink-strong, white);\n    opacity: 0.75;\n    filter: drop-shadow(0 1px 1.5px rgb(0 0 0 / 22%));\n}\n.bar button:hover:not(:disabled),\n.bar button:focus-visible,\n.bar button[aria-expanded='true'] {\n    background: color-mix(in srgb, currentColor 13%, transparent);\n    opacity: 1;\n}\n.bar .close:hover:not(:disabled) {\n    background: rgb(210 45 65 / 20%);\n}\nbutton:disabled {\n    opacity: 0.42;\n    cursor: default;\n}\nbutton:focus-visible,\ninput:focus-visible,\n.custom:focus-within {\n    outline: 2px solid var(--blue);\n    outline-offset: 2px;\n}\n.panel {\n    width: min(304px, calc(100vw - 62px));\n    max-height: calc(100vh - 16px);\n    position: absolute;\n    padding: 14px 16px;\n    overflow: auto;\n    border-radius: 16px;\n    background: rgba(255, 255, 255, 0.97);\n    box-shadow:\n        0 6px 24px rgb(11 28 62 / 15%),\n        0 1px 4px rgb(7 25 59 / 10%);\n}\n.row,\n.heading {\n    justify-content: space-between;\n    gap: 8px;\n}\n.heading {\n    font-weight: 700;\n    font-size: 15px;\n    color: #141a26;\n}\n.heading button {\n    font-size: 12px;\n    color: #556379;\n    height: 24px;\n    padding: 0 4px;\n}\n.heading svg {\n    width: 14px;\n    height: 14px;\n}\n.row,\n.modes {\n    margin-top: 9px;\n}\n.seg {\n    padding: 3px;\n    background: var(--soft);\n    border-radius: 10px;\n}\n.seg button {\n    flex: 1;\n    padding: 0 4px;\n}\n.seg button[aria-pressed='true'] {\n    color: var(--blue);\n    background: white;\n    box-shadow: 0 1px 4px rgb(15 23 42 / 14%);\n}\n.row .seg,\n.colors {\n    width: 192px;\n    max-width: 72%;\n}\n.size button {\n    font-size: 15px;\n}\n.value {\n    font:\n        600 13px 'Segoe UI',\n        sans-serif;\n    font-variant-numeric: tabular-nums;\n    color: #556379;\n    min-width: 36px;\n    text-align: center;\n}\n.row .lines {\n    width: auto;\n    flex: 1;\n}\n.translate {\n    font-weight: 500;\n    gap: 7px;\n    padding: 0;\n}\n.translate:hover:not(:disabled) {\n    background: transparent;\n    color: var(--blue);\n}\n.colors {\n    justify-content: space-between;\n}\n.colors button,\n.custom {\n    border-radius: 50%;\n    width: 21px;\n    height: 21px;\n    min-width: 0;\n    box-shadow: inset 0 0 0 1px rgb(33 55 82 / 14%);\n}\n.colors button[aria-pressed='true'] {\n    outline: 2px solid var(--blue);\n    outline-offset: 2px;\n}\n.custom {\n    background: conic-gradient(#fa6b94, #ffbe67, #fdf18e, #80e5c4, #6f9cfb, #b695ff, #fa6b94);\n    overflow: hidden;\n}\ninput[type='color'] {\n    width: 100%;\n    height: 100%;\n    opacity: 0;\n    padding: 0;\n    cursor: pointer;\n}\ninput[type='range'] {\n    margin-left: auto;\n    min-width: 0;\n    flex: 1;\n    max-width: 144px;\n    accent-color: var(--blue);\n    cursor: pointer;\n    height: 6px;\n}\n.row .value {\n    min-width: 38px;\n    text-align: right;\n}\n.switch {\n    display: flex;\n    align-items: center;\n    flex: none;\n    padding: 3px;\n    border-radius: 99px;\n    width: 38px;\n    height: 22px;\n    justify-content: flex-start;\n    background: var(--line);\n}\n.switch:after {\n    content: '';\n    width: 16px;\n    height: 16px;\n    background: white;\n    border-radius: 50%;\n    box-shadow: 0 1px 4px rgb(15 23 42 / 14%);\n}\n.switch[aria-checked='true'],\n.translate[aria-checked='true'] .switch {\n    justify-content: flex-end;\n    background: var(--blue);\n}\n@media (max-width: 360px) {\n    .panel {\n        padding: 12px;\n        font-size: 12px;\n    }\n    .row {\n        gap: 4px;\n    }\n    .colors {\n        gap: 2px;\n    }\n    .colors button,\n    .custom {\n        width: 18px;\n        height: 18px;\n        padding: 0;\n    }\n    .translate {\n        gap: 3px;\n    }\n}\n"
