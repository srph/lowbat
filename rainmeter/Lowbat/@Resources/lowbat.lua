-- Draws what the Lowbat app last wrote to widget.json: an icon and a percentage for each
-- pinned device. Devices slide in and out as the list changes.

local SLOTS = 6
local GLYPH = { mouse = '[\\xE962]', keyboard = '[\\xE765]', headset = '[\\xE95B]', other = '[\\xE855]' }

-- Layout, in pixels at 100% scale.
local PAD = 8      -- left of each icon
local ICON = 16
local GAP = 6      -- between an icon and its text
local TRAIL = 2    -- after the text
local FINISH = 7   -- extra room after the last device
local BARE = 32    -- width with nothing pinned

-- Motion, in seconds.
local SLIDE = 0.42
local FADE = 0.3
local FRAMES = 45  -- how many frames one run of the timer lasts; see [Frames]
local FRAME = 0.016

-- How strongly a device that is away is drawn.
local AWAY = 0.38

local path, raw, light, items, empty
local started, dirty, lastRead, timerUntil = false, true, -1, 0

function Initialize()
    path = SELF:GetOption('File')
    raw = '{"devices":[]}'
    items = {}
    empty = { from = 0, to = 0, t0 = 0, dur = 0 }
end

-- A tween is a value on its way from one number to another.

local function tween(value)
    return { from = value, to = value, t0 = 0, dur = 0 }
end

local function progress(tw, now)
    if tw.dur <= 0 then return 1 end
    return math.min(1, math.max(0, (now - tw.t0) / tw.dur))
end

local function ease(t)
    return 1 - (1 - t) ^ 4
end

-- Where the tween is now. Linear unless `eased`.
local function at(tw, now, eased)
    local t = progress(tw, now)
    if eased then t = ease(t) end
    return tw.from + (tw.to - tw.from) * t
end

local function aim(tw, to, now, dur, eased)
    if tw.to == to then return end
    tw.from, tw.to, tw.t0, tw.dur = at(tw, now, eased), to, now, dur
end

local function moving(tw, now)
    return progress(tw, now) < 1
end

-- Reading the file.

local function read()
    local file = io.open(path, 'r')
    if not file then return raw end
    local text = file:read('*a')
    file:close()
    if text and text:find('"devices"') then return text end
    return raw
end

local function field(object, key)
    return object:match('"' .. key .. '"%s*:%s*"([^"]*)"') or ''
end

local function flag(object, key)
    return object:match('"' .. key .. '"%s*:%s*(%a+)') == 'true'
end

-- The devices in the file, in order.
local function parse(text)
    local wanted = {}
    local list = text:match('"devices"%s*:%s*(%b[])') or ''
    for object in list:gmatch('%b{}') do
        local level = tonumber(object:match('"level"%s*:%s*(-?%d+)')) or -1
        local online, charging = flag(object, 'online'), flag(object, 'charging')
        local note = (not online and ' (offline)') or (charging and ' (charging)') or (flag(object, 'low') and ' (low)') or ''
        wanted[#wanted + 1] = {
            id = field(object, 'id'),
            tip = field(object, 'name') .. note,
            glyph = GLYPH[field(object, 'kind')] or GLYPH.other,
            text = level >= 0 and (level .. '%') or '[\\x2013]',
            tone = (not online and 'ink') or (flag(object, 'low') and 'low') or (charging and 'charge') or 'ink',
            strength = online and 1 or AWAY,
        }
        if #wanted == SLOTS then break end
    end
    return wanted
end

local function colour(tone)
    if tone == 'low' then return SKIN:GetVariable(light and 'LowLight' or 'Low') end
    if tone == 'charge' then return SKIN:GetVariable(light and 'AccentLight' or 'Accent') end
    return light and '0,0,0' or '255,255,255'
end

local function channels(rgb)
    local r, g, b = rgb:match('(%d+)%s*,%s*(%d+)%s*,%s*(%d+)')
    return tonumber(r) or 255, tonumber(g) or 255, tonumber(b) or 255
end

-- Bring `items` in line with the file. Devices that left stay on while they slide out.
local function sync(wanted, now)
    local byId = {}
    for index, item in ipairs(items) do
        item.was, item.keep = index, false
        byId[item.id] = item
    end

    local nextItems = {}
    for _, want in ipairs(wanted) do
        local item = byId[want.id]
        if not item then
            local r, g, b = channels(colour(want.tone))
            item = {
                id = want.id,
                -- Slide in, unless this is the first look at the file.
                presence = tween(started and 0 or 1),
                strength = tween(want.strength),
                r = tween(r), g = tween(g), b = tween(b),
            }
        end
        local r, g, b = channels(colour(want.tone))
        aim(item.presence, 1, now, SLIDE)
        aim(item.strength, want.strength, now, FADE, true)
        aim(item.r, r, now, FADE, true)
        aim(item.g, g, now, FADE, true)
        aim(item.b, b, now, FADE, true)
        item.tip, item.glyph, item.text, item.tone, item.keep = want.tip, want.glyph, want.text, want.tone, true
        nextItems[#nextItems + 1] = item
    end

    -- Put the leavers back where they were, as long as there is room for them.
    for _, item in ipairs(items) do
        if not item.keep and #nextItems < SLOTS then
            aim(item.presence, 0, now, SLIDE)
            table.insert(nextItems, math.min(item.was, #nextItems + 1), item)
        end
    end
    items = nextItems
    started = true
end

-- Hide a meter and move it to `x`, out of the way.
local function park(meter, x)
    SKIN:Bang('!HideMeter', meter)
    SKIN:Bang('!SetOption', meter, 'X', x)
end

-- Lay everything out for this moment. Returns true while something is still moving.
local function draw(now)
    local scale = tonumber(SKIN:GetVariable('Scale')) or 1
    local ink = light and '0,0,0' or '255,255,255'

    -- Leavers that have finished sliding out are gone for good.
    for index = #items, 1, -1 do
        local item = items[index]
        if not item.keep and not moving(item.presence, now) then table.remove(items, index) end
    end
    -- The lone battery waits for the last device to finish leaving, and makes way at once.
    if #items == 0 then aim(empty, 1, now, FADE, true) else aim(empty, 0, now, FADE / 2, true) end
    local busy = moving(empty, now)

    local x = 0
    for slot = 1, SLOTS do
        local item = items[slot]
        local icon, text, tip = 'Icon' .. slot, 'Text' .. slot, 'Tip' .. slot
        if item then
            local t = at(item.presence, now)
            -- The slot opens first and its contents fade in once there is room for them.
            local shown = math.min(1, math.max(0, (t - 0.5) / 0.5))
            local alpha = math.floor(at(item.strength, now, true) * shown * 255 + 0.5)
            local rgb = string.format('%d,%d,%d', at(item.r, now, true), at(item.g, now, true), at(item.b, now, true))

            SKIN:Bang('!ShowMeter', icon)
            SKIN:Bang('!ShowMeter', text)
            SKIN:Bang('!ShowMeter', tip)
            SKIN:Bang('!SetOption', icon, 'Text', item.glyph)
            SKIN:Bang('!SetOption', icon, 'FontColor', rgb .. ',' .. alpha)
            SKIN:Bang('!SetOption', icon, 'X', x + (PAD + ICON / 2) * scale)
            SKIN:Bang('!SetOption', text, 'Text', item.text)
            -- Only the icon takes the charging colour; a low battery colours both.
            SKIN:Bang('!SetOption', text, 'FontColor', (item.tone == 'charge' and ink or rgb) .. ',' .. math.floor(alpha * 0.92))
            SKIN:Bang('!SetOption', text, 'X', x + (PAD + ICON + GAP) * scale)
            SKIN:Bang('!UpdateMeter', text)

            local full = (PAD + ICON + GAP + TRAIL) * scale + SKIN:GetMeter(text):GetW()
            local width = full * ease(t)
            SKIN:Bang('!SetOption', tip, 'X', x)
            SKIN:Bang('!SetOption', tip, 'W', math.max(1, width))
            SKIN:Bang('!SetOption', tip, 'ToolTipText', item.tip)
            x = x + width
            -- The window is as wide as its rightmost meter, hidden ones included. One that isn't
            -- drawn yet must not reach past the rest, or it pushes them away from the tray.
            if shown <= 0 then
                park(icon, x)
                park(text, x)
            end

            busy = busy or moving(item.presence, now) or moving(item.strength, now) or moving(item.r, now)
                or moving(item.g, now) or moving(item.b, now)
        else
            park(icon, 0)
            park(text, 0)
            park(tip, 0)
        end
    end

    -- With nothing pinned, a lone battery marks the spot. It keeps to the right edge, which
    -- is the one that stays put while the widget changes width.
    local width = math.ceil(math.max(BARE * scale, x + FINISH * scale))
    local bare = at(empty, now, true)
    SKIN:Bang(bare > 0 and '!ShowMeter' or '!HideMeter', 'Empty')
    SKIN:Bang('!SetOption', 'Empty', 'FontColor', ink .. ',' .. math.floor(bare * 255))
    SKIN:Bang('!SetOption', 'Empty', 'X', width - BARE / 2 * scale)
    SKIN:Bang('!SetVariable', 'HoverInk', ink)
    SKIN:Bang('!SetVariable', 'BgW', width)
    return busy
end

function Update()
    local now = os.clock()

    -- Frames come 60 times a second while something moves; the file doesn't need that.
    if now - lastRead >= 0.05 or now < lastRead then
        lastRead = now
        local text = read()
        local nowLight = SKIN:GetMeasure('Theme'):GetValue() == 1
        if text ~= raw or nowLight ~= light or not started then
            raw, light = text, nowLight
            -- A change of theme goes through here too, and recolours everything in place.
            sync(parse(raw), now)
            dirty = true
        end
    end

    if dirty or timerUntil > 0 then
        local busy = draw(now)
        dirty = false
        if busy and now > timerUntil - 0.1 then
            -- Run the frame timer again; it stops by itself after FRAMES frames.
            SKIN:Bang('!CommandMeasure', 'Frames', 'Stop 1')
            SKIN:Bang('!CommandMeasure', 'Frames', 'Execute 1')
            timerUntil = now + FRAMES * FRAME
        elseif not busy and timerUntil > 0 then
            SKIN:Bang('!CommandMeasure', 'Frames', 'Stop 1')
            timerUntil = 0
        end
    end
    return #items
end
