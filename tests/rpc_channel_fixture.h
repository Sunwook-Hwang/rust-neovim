// Route production API adapters to the channel driver's observable services.
#include "unpacker_fixture.h"
#ifdef REOVIM_RUST_CORE
# define reovim_api_indirect_reovim_rpc_error fixture_unpacker_error
# define reovim_api_api_clear_error_native api_clear_error
# define reovim_api_api_free_object_native api_free_object
# define reovim_api_api_free_dict_native api_free_dict
# define reovim_api_copy_dict_native copy_dict
# define reovim_api_direct_remote_ui_flush_pending_data remote_ui_flush_pending_data
# define reovim_api_direct_remote_ui_disconnect remote_ui_disconnect
#endif
