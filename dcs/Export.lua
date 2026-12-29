-- Sortiescope exporter. Lives in Saved Games\DCS\Scripts\Sortiescope\Export.lua and is loaded by one
-- line in Scripts\Export.lua. Sends flight data to the app on this PC over UDP. Function names are
-- from the DCS install: Scripts\Export.lua and API\Sim_ControlAPI.md.
-- Messages are tab-separated lines, read by src\proto.rs. Change both together.

local PORT, MAX = 42674, 8000 -- LuaSocket refuses datagrams over 8192 bytes
local EVERY = { own = 1 / 30, objects = 1 / 10, sensors = 1 / 5, slow = 1, info = 10, displays = 1 / 10, cost = 10, names = 60, ground = 5 }

local prev = {
  start = LuaExportStart, stop = LuaExportStop, after = LuaExportAfterNextFrame,
}
local udp, session, seq, buf, size
local due, seen, errors, told = {}, {}, 0, {}
local cost = { n = 0, sum = 0, most = 0 }

local function flush()
  if udp and size > 0 then
    seq = seq + 1
    udp:send("S1\t" .. session .. "\t" .. seq .. "\n" .. table.concat(buf, "\n"))
  end
  buf, size = {}, 0
end

local function text(v) return (tostring(v == nil and "" or v):gsub("[%c]", " ")) end
local function num(v)
  if v == true then return "1" elseif v == false then return "0" end
  v = tonumber(v)
  if not v or v ~= v or v == math.huge or v == -math.huge then return "" end
  return (string.format("%.7f", v):gsub("0+$", ""):gsub("%.$", ""))
end

local function line(...)
  local s = table.concat({ ... }, "\t")
  if #s > MAX then return end
  if size + #s > MAX then flush() end
  buf[#buf + 1] = s
  size = size + #s + 1
end

local function own(key, ...)
  local v, n = { ... }, select("#", ...)
  for i = 1, n do v[i] = num(v[i]) end
  line("K", key, unpack(v, 1, n))
end

-- One failing reading must not take the others down with it.
local function try(f, ...)
  local ok, a, b, c = pcall(f, ...)
  if ok then return a, b, c end
  a = text(a)
  if not told[a] and errors < 20 then
    told[a] = true
    line("W", a:sub(1, 400))
  end
  errors = errors + 1
  if errors <= 3 and log and log.write then pcall(log.write, "SORTIESCOPE", log.ERROR, tostring(a)) end
end

local function each_object(list)
  for id, o in pairs(list or {}) do
    local p = o.LatLongAlt
    if p and p.Lat and p.Long and p.Alt then
      if not seen[id] then
        seen[id] = true
        local k, f = o.Type or {}, o.Flags or {}
        line("I", num(id), text(o.CoalitionID), num(k.level1), num(k.level2), num(k.level3), num(k.level4),
          num(o.Country), f.Human and "1" or "0", text(o.Name), text(o.UnitName), text(o.GroupName))
      end
      line("P", num(id), num(p.Lat), num(p.Long), num(p.Alt), num(o.Heading), num(o.Pitch), num(o.Bank))
    end
  end
end

local function read_own()
  local self_id, g = LoGetPlayerPlaneId(), LoGetAccelerationUnits()
  if not self_id then return end
  own("self", self_id)
  -- LoGetSelfData works even when a server hides other objects.
  local o = LoGetSelfData()
  if o then each_object({ [self_id] = o }) end
  if g then own("g", g.x, g.y, g.z) end
  own("aoa", LoGetAngleOfAttack())
  own("speed", LoGetIndicatedAirSpeed(), LoGetTrueAirSpeed(), LoGetMachNumber(), LoGetVerticalVelocity())
  own("agl", LoGetAltitudeAboveGroundLevel())
end

local function read_objects()
  each_object(LoGetWorldObjects())
  each_object(LoGetWorldObjects("ballistic"))
  line("F") -- a full list went out: anything missing from it for a while is gone
end

local function target(kind, t)
  if t and t.position and t.position.p then
    own(kind, t.ID, t.distance, t.convergence_velocity, t.delta_psi, t.fim, t.fin, t.mach, t.flags, t.isjamming)
  end
end

local function read_sensors()
  local r = LoGetTWSInfo()
  own("rwr", r and r.Mode or 0)
  for _, e in pairs(r and r.Emitters or {}) do
    local k = e.Type or {}
    local signal = ({ scan = 1, lock = 2, missile_radio_guided = 3, track_while_scan = 4 })[e.SignalType] or 0
    own("emitter", e.ID, e.Azimuth, e.Power, e.Priority, signal, k.level1, k.level2, k.level3, k.level4)
  end
  for _, t in pairs(LoGetTargetInformation() or {}) do target("contact", t) end
  for _, t in pairs(LoGetLockedTargetInformation() or {}) do target("locked", t) end
  local s = LoGetSightingSystemInfo()
  if s then
    local z = s.ScanZone or {}
    local p, w = z.position or {}, z.size or {}
    own("radar", s.radar_on, s.optical_system_on, s.ECM_on, s.LaunchAuthorized, p.azimuth, p.elevation, w.azimuth, w.elevation, s.scale and s.scale.distance)
  end
  own("sensors_done")
end

-- The text on the cockpit displays. Detailed modules (F/A-18C) give nothing for the readings above.
-- One display per round, to keep each frame short. Those that change, and the radar warning, are read
-- three times as often as the search for new ones. Long texts go in parts.
local DISPLAYS, search, busy, round = 20, 0, {}, 0
local sent = {}
local function dump(name, key, s)
  if type(s) ~= "string" or (sent[name .. key] or "") == s then return end
  sent[name .. key] = s
  s = text((s:gsub("\n", "\\n")))
  -- At least once: a display that went dark is news too.
  for i = 1, math.max(1, #s), 7000 do line("E", name, num(key), num(i), s:sub(i, i + 6999)) end
end

local function read_display()
  if not list_indication then return end
  round = round + 1
  local n
  if round % 4 ~= 0 and #busy > 0 then
    n = table.remove(busy, 1)
  else
    search = search % DISPLAYS + 1
    n = search
    for i = #busy, 1, -1 do if busy[i] == n then table.remove(busy, i) end end
  end
  local before, s = sent["display" .. n], list_indication(n)
  if type(s) ~= "string" then return end
  if (before and before ~= s) or s:find("RWR_", 1, true) then busy[#busy + 1] = n end
  dump("display", n, s)
end

-- Values the helmet display and the stick use: radar warning directions, datalink, missile ranges.
local WANT = { "^HMD_IN_RWR_", "^HMD_IN_DL_", "^HMD_STR_DL_", "^HMD_IN_AA_", "^HMD_F16_IN_RWR", "^BASE_SENSOR_STICK_.*NORMED", "^BASE_SENSOR_RUDDER_NORMED", "^BASE_SENSOR_.*THROTTLE", "^BASE_SENSOR_FUEL_TOTAL" }
local handles, shown = {}, {}
local function find_values()
  if not (list_cockpit_params and get_param_handle) then return end
  for name in list_cockpit_params():gmatch("([%w_]+):") do
    for _, w in ipairs(WANT) do
      if not handles[name] and name:find(w) then handles[name] = get_param_handle(name) end
    end
  end
end

local function read_values()
  local list = {}
  for name, h in pairs(handles) do
    local v = h:get()
    v = type(v) == "number" and string.format("%.4g", v) or text(v)
    if shown[name] ~= v then
      shown[name] = v
      list[#list + 1] = name .. "=" .. v
    end
  end
  if #list > 0 then line("E", "values", unpack(list)) end
end

local function read_slow()
  line("A", LoIsOwnshipExportAllowed() and "1" or "0", LoIsObjectExportAllowed() and "1" or "0", LoIsSensorExportAllowed() and "1" or "0")
  line("M", "pilot", text(LoGetPilotName()))
  line("M", "mission_start", num(LoGetMissionStartTime()))
  if not LoIsOwnshipExportAllowed() then return end
  local e, m, c, w = LoGetEngineInfo(), LoGetMechInfo(), LoGetSnares(), LoGetPayloadInfo()
  if e then
    local rpm, temp, flow, hyd = e.RPM or {}, e.Temperature or {}, e.FuelConsumption or {}, e.HydraulicPressure or {}
    own("engine", rpm.left, rpm.right, temp.left, temp.right, flow.left, flow.right, e.fuel_internal, e.fuel_external, hyd.left, hyd.right)
  end
  if m then
    local v = function(k) return m[k] and m[k].value end
    own("mech", v("gear"), v("flaps"), v("speedbrakes"), v("hook"), v("canopy"), v("wing"))
  end
  if c then own("snares", c.chaff, c.flare) end
  if w then
    own("stations", w.CurrentStation, w.Cannon and w.Cannon.shells)
    for i, s in pairs(w.Stations or {}) do
      local k = s.weapon or {}
      own("station", i, s.count, k.level1, k.level2, k.level3, k.level4)
    end
  end
end

-- Sent when it changes, and again with every "info" round in case a packet got lost.
local function changed(name, ...)
  local s = table.concat({ ... }, "\t")
  if sent[name] ~= s then
    sent[name] = s
    line("E", name, ...)
  end
end

-- What is broken or warning, all of it every time, so an end shows too.
local function read_failures()
  local list = {}
  for name, on in pairs(LoGetMCPState() or {}) do if on then list[#list + 1] = text(name) end end
  table.sort(list)
  changed("failed", unpack(list))
end

local function read_mode()
  local n = LoGetNavigationInfo()
  if not n then return end
  local m, a, r = n.SystemMode or {}, n.ACS or {}, n.Requirements or {}
  local auto = a.autothrust == true or a.autothrust == 1
  changed("mode", text(m.master), text(m.submode), text(a.mode), auto and "1" or "0")
  own("target", r.roll, r.pitch, r.speed, r.vertical_speed, r.altitude)
end

local function read_wind()
  local w = LoGetVectorWindVelocity()
  if w then own("wind", w.x, w.y, w.z) end
end

local function waypoint(w)
  local p = w.world_point
  local g = p and LoLoCoordinatesToGeoCoordinates(p.x, p.z)
  if not g then return end
  return table.concat({ num(w.this_point_num), num(g.latitude), num(g.longitude), num(p.y), num(w.speed_req), num(w.estimated_time), (text(w.point_action):gsub(" ", "_")) }, " ")
end

local function read_route()
  local r = LoGetRoute()
  if not r then return end
  local list = {}
  for _, w in pairs(r.route or {}) do list[#list + 1] = waypoint(w) end
  table.sort(list, function(a, b) return tonumber(a:match("^%S*")) < tonumber(b:match("^%S*")) end)
  changed("route", unpack(list))
  changed("next_waypoint", num(r.goto_point and r.goto_point.this_point_num))
end

-- The height of the ground around the aircraft, only while the app's setting is on (then ground.txt
-- is there). Squares of 16 by 16 points, 240 points to a degree, the nearest square first.
local SIDE, POINTS, AROUND = 16, 240, 12
local ground = {}
local function ground_at(lat, lon)
  local p = LoGeoCoordinatesToLoCoordinates(lon, lat)
  return p and p.x, p and p.z
end

local function look_at_ground()
  local f = io.open(lfs.writedir() .. "/Scripts/Sortiescope/ground.txt", "r")
  if f then f:close() end
  local o = f and LoGetSelfData()
  local p, agl = o and o.LatLongAlt, f and LoGetAltitudeAboveGroundLevel()
  if not (p and agl) then ground.on = false return end
  local x, z = ground_at(p.Lat, p.Long)
  local h = x and LoGetAltitude(x, z)
  -- Only believed when it fits the height the aircraft itself gives.
  ground.on = h ~= nil and math.abs(p.Alt - agl - h) < 100
  own("ground", h, p.Alt - agl, ground.many)
  local r, c = math.floor(p.Lat * POINTS / SIDE), math.floor(p.Long * POINTS / SIDE)
  if r ~= ground.r or c ~= ground.c then ground.r, ground.c, ground.all = r, c, false end
end

local function next_square()
  for k = 0, AROUND do
    for r = ground.r - k, ground.r + k do
      for c = ground.c - k, ground.c + k, (r == ground.r - k or r == ground.r + k) and 1 or math.max(1, 2 * k) do
        local key = r .. " " .. c
        if not ground.done[key] then
          ground.done[key] = true
          local s, deg = { r = r, c = c, n = 0, h = {} }, SIDE / POINTS
          s.x1, s.z1 = ground_at(r * deg, c * deg)
          s.x2, s.z2 = ground_at(r * deg, (c + 1) * deg)
          s.x3, s.z3 = ground_at((r + 1) * deg, c * deg)
          s.x4, s.z4 = ground_at((r + 1) * deg, (c + 1) * deg)
          return s
        end
      end
    end
  end
  ground.all = true
end

local function read_ground()
  local s = ground.square or next_square()
  ground.square = s
  if not s then ground.on = true return end
  local began = os.clock()
  for _ = 1, ground.many do
    local v, u = math.floor(s.n / SIDE) / SIDE, s.n % SIDE / SIDE
    local a, b, c, d = (1 - v) * (1 - u), (1 - v) * u, v * (1 - u), v * u
    local h = LoGetAltitude(a * s.x1 + b * s.x2 + c * s.x3 + d * s.x4, a * s.z1 + b * s.z2 + c * s.z3 + d * s.z4)
    s.n = s.n + 1
    s.h[s.n] = string.format("%.0f", h)
    if s.n == SIDE * SIDE then
      line("G", s.r, s.c, table.concat(s.h, " "))
      ground.square = nil
      break
    end
  end
  -- Never more than a small part of a frame.
  if os.clock() - began > 0.0015 then ground.many = math.max(2, math.floor(ground.many / 2)) end
  ground.on = true
end

local function ready(name, t)
  if t < (due[name] or 0) then return false end
  due[name] = t + EVERY[name]
  return true
end

local function frame()
  if not udp then return end
  local t = LoGetModelTime()
  if not t then return end
  if ground.on and not ground.all and LoIsOwnshipExportAllowed() then
    ground.on = false -- stays off when it fails, until the next look
    try(read_ground)
  end
  local a, b, c, d, e = ready("own", t), ready("objects", t), ready("sensors", t), ready("slow", t), ready("displays", t)
  if not (a or b or c or d or e) then return end
  if ready("info", t) then seen, sent, shown = {}, {}, {} end -- names go out again now and then, UDP can lose them
  line("T", num(t))
  if a and LoIsOwnshipExportAllowed() then try(read_own) end
  if b and LoIsObjectExportAllowed() then try(read_objects) end
  if c and LoIsSensorExportAllowed() then try(read_sensors) end
  if c and LoIsSensorExportAllowed() and LoIsOwnshipExportAllowed() then
    if ready("names", t) then try(find_values) end
    try(read_values)
  end
  if e and LoIsSensorExportAllowed() and LoIsOwnshipExportAllowed() then try(read_display) end
  if d then try(read_slow) end
  if d and LoIsOwnshipExportAllowed() then
    try(read_mode)
    try(read_failures)
    try(read_wind)
    try(read_route)
    if ready("ground", t) then try(look_at_ground) end
  end
  flush()
end

function LuaExportStart()
  pcall(function()
    package.path = package.path .. ";" .. lfs.currentdir() .. "/LuaSocket/?.lua"
    package.cpath = package.cpath .. ";" .. lfs.currentdir() .. "/LuaSocket/?.dll"
    due, seen, sent, seq, errors, buf, size = {}, {}, {}, 0, 0, {}, 0
    told, cost = {}, { n = 0, sum = 0, most = 0 }
    search, busy, round, handles, shown = 0, {}, 0, {}, {}
    ground = { done = {}, many = 32 }
    session = tostring(os.time())
    udp = require("socket").udp()
    udp:settimeout(0)
    udp:setpeername("127.0.0.1", PORT)
    line("B")
    flush()
  end)
  if prev.start then return prev.start() end
end

-- How much time all of this takes from DCS, and how fast DCS runs.
local function measured()
  local clock = os.clock or function() return 0 end
  local began = clock()
  frame()
  local now = clock()
  local c = cost
  c.n, c.sum, c.most, c.since = c.n + 1, c.sum + now - began, math.max(c.most, now - began), c.since or began
  if now - c.since >= EVERY.cost then
    own("cost", c.sum / c.n * 1000, c.most * 1000, c.n / (now - c.since))
    cost = { n = 0, sum = 0, most = 0 }
  end
end

function LuaExportAfterNextFrame()
  try(measured)
  if prev.after then return prev.after() end
end

function LuaExportStop()
  pcall(function()
    line("Z")
    flush()
    udp:close()
  end)
  udp = nil
  if prev.stop then return prev.stop() end
end
