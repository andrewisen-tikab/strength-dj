import { QueryClient, QueryClientProvider, useQuery } from "@tanstack/solid-query"
import { Errored, Loading, snapshot } from "solid-js"
import { ZodError } from "zod"

import { Button } from "~/components/ui/button"
import { Spinner } from "~/components/ui/spinner"

import mark from "./logo/mark.png"
import { Player } from "./Player"
import { libraryQuery } from "./queries"

const client = new QueryClient({
  defaultOptions: {
    queries: {
      networkMode: "always",
      refetchOnWindowFocus: false,
      // Data in the wrong shape will not fix itself, so only network trouble is worth a retry.
      retry: (failures, error) => !(error instanceof ZodError) && failures < 2,
    },
  },
})

function Library() {
  const library = useQuery(libraryQuery)
  // Query data is a deep reactive proxy. The frame loop and waveforms need the plain values.
  const all = () => snapshot(library.data)
  return <Player tracks={all().tracks} playlists={all().playlists} />
}

function LibraryError(props: { error: unknown; retry: () => void }) {
  return (
    <div class="dark grid h-full place-content-center justify-items-center gap-6 bg-background px-8 text-center text-foreground">
      <div>
        <h1 class="text-[26px] leading-8 font-extrabold tracking-[-0.02em]">
          Couldn’t load your library
        </h1>
        <p class="mt-2 text-[15px] leading-[22px] text-sub">
          {props.error instanceof ZodError
            ? "The track list isn’t in the expected format. Export it again."
            : "Check your connection, then try again."}
        </p>
      </div>
      <Button size="action" onClick={() => props.retry()}>
        Try again
      </Button>
    </div>
  )
}

export default function App() {
  return (
    <QueryClientProvider client={client}>
      <Errored
        fallback={(error, reset) => (
          <LibraryError
            error={error()}
            retry={() => {
              void client.resetQueries({ queryKey: libraryQuery().queryKey })
              reset()
            }}
          />
        )}
      >
        <Loading
          fallback={
            <div class="dark grid h-full place-content-center justify-items-center gap-8 bg-background text-foreground">
              <img src={mark} alt="Strength DJ" class="h-20" />
              <Spinner class="size-6" />
            </div>
          }
        >
          <Library />
        </Loading>
      </Errored>
    </QueryClientProvider>
  )
}
