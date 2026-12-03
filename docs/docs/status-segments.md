---
title: Script status segments
sidebar_label: Status segments (retired)
hide_title: true
description: "The segments the status bar carries."
---
# Script status segments

`dropterm.status_segment` is retired, and what this page taught lives on the [bands page](bands.md): the ctx a chip reads is [the status mirror a band view receives](bands.md#the-band-views-ctx), the refresh triggers are [when a band view is asked](bands.md#when-a-band-view-is-asked), and a chip's order is its registration order, the ordering key being gone. A status chip is now a panel view in the `chips` band ([retired: `dropterm.status_segment`](bands.md#retired-droptermstatus_segment)).
