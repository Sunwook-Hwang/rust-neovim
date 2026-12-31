// Both unpackers use the driver's controlled method lookup and error recorder.
// The Rust host table names the production API adapters directly.
#ifdef REOVIM_RUST_CORE
# define reovim_api_dispatch_native msgpack_rpc_get_handler_for
# define reovim_api_indirect_reovim_unpacker_error fixture_unpacker_error
static void fixture_unpacker_error(Error *error, int type, const char *message)
{
  api_set_error(error, type, "%s", message);
}
#endif
