-- session.list, each session with its terminals' program status records (OSC 7501).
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
end
return list
