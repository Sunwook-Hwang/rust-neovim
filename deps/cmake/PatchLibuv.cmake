# Runs in the source folder of libuv 1.52.1, after the download.
#
# macOS: uv__fsevents_close() makes the thread of the FSEvents stream build the stream anew without the closed folder,
# and waits until that is done. The stream is made by a daemon of the system (fseventsd), which takes 20 ms on a quiet
# machine and up to 2 s while other programs write many files. All that time the editor stood still, and what changed
# in the other watched folders between the old stream and the new one was never told.
#
# Now the stream stays as it is while another folder is watched: the callback asks the list of the handles, and the
# closed one is not in it any more. The next start builds the stream anew as before. The last close ends the stream.
#
# Nothing needs the wait. The handle leaves state->fsevent_handles under state->fsevent_mutex before the signal. Both
# places of the other thread that use a handle, uv__fsevents_event_cb() and uv__fsevents_reschedule(), take it from
# that list and hold the mutex as long as they use it; the handle in the signal is only compared with NULL. The count
# is written by the thread of the loop alone, which is the one that closes.
set(file src/unix/fsevents.c)
set(waits "  err = uv__cf_loop_signal(handle->loop, handle, kUVCFLoopSignalClosing);
  if (err)
    return UV__ERR(err);

  /* Wait for deinitialization */
  uv_sem_wait(&state->fsevent_sem);
")
set(goes_on "  err = 0;
  if (state->fsevent_handle_count == 0)
    err = uv__cf_loop_signal(handle->loop, handle, kUVCFLoopSignalRegular);
  if (err)
    return UV__ERR(err);
")
file(READ ${file} text)
string(FIND "${text}" "${waits}" at)
if(at EQUAL -1)
  string(FIND "${text}" "${goes_on}" done)
  if(done EQUAL -1)
    message(FATAL_ERROR "${file} is not the one of libuv 1.52.1: look at uv__fsevents_close() again")
  endif()
  return()
endif()
string(REPLACE "${waits}" "${goes_on}" text "${text}")
file(WRITE ${file} "${text}")
message(STATUS "libuv: closing a watched folder does not wait for the system")
