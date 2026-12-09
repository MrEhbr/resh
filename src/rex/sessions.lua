-- session.list, each session with its terminals' program status records (OSC 7501), and the
-- working directory of its focused pane with the home directory of the machine it runs on.
rex.call("session.attach_all", { event_scope = "session" })
local list = assert(rex.call("session.list"))
for _, session in ipairs(list.sessions) do
  session.records = {}
  local blocks = rex.call("session.list_blocks", { session_id = session.session_id })
  for _, block in ipairs(blocks and blocks.blocks or {}) do
    if block.creator_name == "com.superlogical.terminal" then
      local status = rex.call("com.superlogical.terminal.program_status", {
        session_id = session.session_id,
        block_id = block.block_id,
        args = {},
      })
      for _, record in ipairs(status and status.records or {}) do
        table.insert(session.records, {
          state = record.state,
          kind = record.kind,
          msg = record.msg,
          app = record.effective_app,
          block_id = block.block_id,
        })
      end
    end
  end
  local view = rex.call("session.view", { session_id = session.session_id })
  for _, window in ipairs(view and view.windows or {}) do
    if window.window_id == view.active_window_id and window.focused_block_id then
      local process = rex.call("com.superlogical.terminal.process", {
        session_id = session.session_id,
        block_id = window.focused_block_id,
        args = {},
      })
      if process then
        session.cwd = (process.foreground or process.child or {}).cwd
        session.home = process.home
      end
    end
  end
end
return list
