import { type ComponentProps, dynamic, type JSX, type ValidComponent } from "@solidjs/web"
import { cva, type VariantProps } from "class-variance-authority"
import { isStatic, merge, omit } from "solid-js"

import { Separator, type SeparatorProps } from "~/components/ui/separator"
import { cn } from "~/lib/utils"

type ItemGroupProps = ComponentProps<"div">

const ItemGroup = (props: ItemGroupProps) => (
  <div
    data-slot="item-group"
    role="list"
    {...props}
    class={cn(
      "group/item-group flex w-full flex-col gap-4 has-data-[size=sm]:gap-2.5 has-data-[size=xs]:gap-2",
      props.class,
    )}
  />
)

type ItemSeparatorProps = SeparatorProps

const ItemSeparator = (props: ItemSeparatorProps) => (
  <Separator
    data-slot="item-separator"
    orientation="horizontal"
    {...props}
    class={cn("my-2", props.class)}
  />
)

const itemVariants = cva(
  "group/item flex w-full flex-wrap items-center rounded-2xl border text-sm transition-colors duration-100 outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 [a]:transition-colors [a]:hover:bg-muted",
  {
    variants: {
      variant: {
        default: "border-transparent",
        outline: "border-border",
        muted: "border-transparent bg-muted/50",
      },
      size: {
        default: "gap-3.5 px-4 py-3.5",
        sm: "gap-3.5 px-3.5 py-3",
        xs: "gap-2.5 px-3 py-2.5 in-data-[slot=menu-content]:p-0",
      },
    },
    defaultVariants: {
      variant: "default",
      size: "default",
    },
  },
)

type ItemProps<T extends ValidComponent = "div"> = {
  as?: T
  class?: string | undefined
  children?: JSX.Element
} & VariantProps<typeof itemVariants> &
  Omit<ComponentProps<T>, "as" | "class" | "children">

const Item = <T extends ValidComponent = "div">(rawProps: ItemProps<T>) => {
  const local = merge(
    { as: "div" as T, variant: "default", size: "default" } as const,
    rawProps,
  ) as ItemProps
  const others = omit(rawProps as ItemProps, "as", "class", "variant", "size")
  const Comp = dynamic(() => local.as ?? "div", {
    static: isStatic(rawProps, "as"),
  })
  return (
    <Comp
      class={cn(itemVariants({ variant: local.variant, size: local.size }), local.class)}
      data-size={local.size}
      data-slot="item"
      data-variant={local.variant}
      {...others}
    />
  )
}

const itemMediaVariants = cva(
  "flex shrink-0 items-center justify-center gap-2 group-has-data-[slot=item-description]/item:translate-y-0.5 group-has-data-[slot=item-description]/item:self-start [&_svg]:pointer-events-none",
  {
    variants: {
      variant: {
        default: "bg-transparent",
        icon: "[&_svg:not([class*='size-'])]:size-4",
        image:
          "size-10 overflow-hidden rounded-xl group-data-[size=sm]/item:size-8 group-data-[size=xs]/item:size-6 group-data-[size=xs]/item:rounded-lg [&_img]:size-full [&_img]:object-cover",
      },
    },
    defaultVariants: {
      variant: "default",
    },
  },
)

type ItemMediaProps = ComponentProps<"div"> & VariantProps<typeof itemMediaVariants>

const ItemMedia = (rawProps: ItemMediaProps) => {
  const local = merge({ variant: "default" } as const, rawProps)
  const others = omit(rawProps, "class", "variant")
  return (
    <div
      class={cn(itemMediaVariants({ variant: local.variant }), local.class)}
      data-slot="item-media"
      data-variant={local.variant}
      {...others}
    />
  )
}

type ItemContentProps = ComponentProps<"div">

const ItemContent = (props: ItemContentProps) => (
  <div
    data-slot="item-content"
    {...props}
    class={cn(
      "flex flex-1 flex-col gap-1 group-data-[size=xs]/item:gap-0.5 [&+[data-slot=item-content]]:flex-none",
      props.class,
    )}
  />
)

type ItemTitleProps = ComponentProps<"div">

const ItemTitle = (props: ItemTitleProps) => (
  <div
    data-slot="item-title"
    {...props}
    class={cn(
      "line-clamp-1 flex w-fit items-center gap-2 text-sm leading-snug font-medium underline-offset-4",
      props.class,
    )}
  />
)

type ItemDescriptionProps = ComponentProps<"p">

const ItemDescription = (props: ItemDescriptionProps) => (
  <p
    data-slot="item-description"
    {...props}
    class={cn(
      "line-clamp-2 text-left text-sm font-normal text-muted-foreground [&>a]:underline [&>a]:underline-offset-4 [&>a:hover]:text-primary",
      props.class,
    )}
  />
)

type ItemActionsProps = ComponentProps<"div">

const ItemActions = (props: ItemActionsProps) => (
  <div data-slot="item-actions" {...props} class={cn("flex items-center gap-2", props.class)} />
)

type ItemHeaderProps = ComponentProps<"div">

const ItemHeader = (props: ItemHeaderProps) => (
  <div
    data-slot="item-header"
    {...props}
    class={cn("flex basis-full items-center justify-between gap-2", props.class)}
  />
)

type ItemFooterProps = ComponentProps<"div">

const ItemFooter = (props: ItemFooterProps) => (
  <div
    data-slot="item-footer"
    {...props}
    class={cn("flex basis-full items-center justify-between gap-2", props.class)}
  />
)

export {
  Item,
  ItemActions,
  ItemContent,
  ItemDescription,
  ItemFooter,
  ItemGroup,
  ItemHeader,
  ItemMedia,
  itemMediaVariants,
  ItemSeparator,
  ItemTitle,
  itemVariants,
}
