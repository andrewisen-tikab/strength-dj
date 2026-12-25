import type { ComponentProps } from "@solidjs/web"
import * as SliderPrimitive from "@ui-sdk/solid/slider"
import { createMemo, For, merge, omit } from "solid-js"

import { cn } from "~/lib/utils"
type SliderProps = Omit<ComponentProps<typeof SliderPrimitive.Slider<number[]>>, "class"> & {
  class?: string
  thumbLabels?: readonly string[]
}
const Slider = (props: SliderProps) => {
  const local = merge({ min: 0, max: 100, defaultValue: [50] }, props)
  const rest = omit(props, "thumbLabels")

  const thumbCount = createMemo(() => (local.value ?? local.defaultValue).length)
  return (
    <SliderPrimitive.Slider<number[]>
      defaultValue={local.defaultValue}
      min={local.min}
      max={local.max}
      {...rest}
      class={cn(
        "w-full data-[orientation=vertical]:h-full data-[orientation=vertical]:w-auto",
        props.class,
      )}
    >
      <SliderPrimitive.SliderControl class="relative flex w-full touch-none items-center select-none data-[orientation=vertical]:h-full data-[orientation=vertical]:min-h-40 data-[orientation=vertical]:w-auto data-[orientation=vertical]:flex-col data-disabled:opacity-50">
        <SliderPrimitive.SliderTrack class="relative grow rounded-full bg-input/90 select-none data-[orientation=horizontal]:h-2 data-[orientation=horizontal]:w-full data-[orientation=vertical]:h-full data-[orientation=vertical]:w-2">
          <SliderPrimitive.SliderIndicator class="bg-primary data-[orientation=horizontal]:h-full data-[orientation=vertical]:w-full" />
          <For each={Array.from({ length: thumbCount() }, (_, index) => index)}>
            {(index) => (
              <SliderPrimitive.SliderThumb
                index={index}
                aria-label={props.thumbLabels?.[index] ?? `Value ${index + 1}`}
                class="block h-4 w-6 shrink-0 rounded-full bg-white shadow-md ring-1 ring-black/10 transition-[color,box-shadow,background-color] select-none not-dark:bg-clip-padding hover:ring-4 hover:ring-ring/30 disabled:pointer-events-none disabled:opacity-50 has-[:focus-visible]:ring-4 has-[:focus-visible]:ring-ring/30 has-[:focus-visible]:outline-hidden data-[orientation=vertical]:h-6 data-[orientation=vertical]:w-4"
              />
            )}
          </For>
        </SliderPrimitive.SliderTrack>
      </SliderPrimitive.SliderControl>
    </SliderPrimitive.Slider>
  )
}
export { Slider, type SliderProps }
