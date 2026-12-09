-- The end of the screen and scrollback of pane `block_id` of session `session_id`, else of its
-- focused pane, as escape sequences, reading at most `max_bytes` per call; no content when the
-- session has no focused pane.
rex.call("session.attach_all", { event_scope = "session" })
local args = rex.args
local block = args.block_id
if not block then
  local view = assert(rex.call("session.view", { session_id = args.session_id }))
  for _, window in ipairs(view.windows or {}) do
    if window.window_id == view.active_window_id then
      block = window.focused_block_id
    end
  end
  if not block then
    return {}
  end
end

local function terminal(method, method_args)
  return assert(rex.call("com.superlogical.terminal." .. method, {
    session_id = args.session_id,
    block_id = block,
    args = method_args,
  }))
end

local screen = terminal("format", { format = "vt", trim = true, max_bytes = args.max_bytes })
if not (screen.id and screen.total) then
  return { content = screen.content }
end
local offset = math.max(screen.total - args.max_bytes, #screen.content)
local parts = { offset == #screen.content and screen.content or "" }
while true do
  local part = terminal("blob_read", { id = screen.id, offset = offset, max_bytes = args.max_bytes })
  table.insert(parts, part.data)
  if part.eof or #part.data == 0 then
    return { content = table.concat(parts) }
  end
  offset = offset + #part.data
end
