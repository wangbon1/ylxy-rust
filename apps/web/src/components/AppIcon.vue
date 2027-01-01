<script setup lang="ts">
import catalogue from '../design/icons.json'
import { computed } from 'vue'
const props=defineProps<{name:string;className?:string}>()
const aliases:Record<string,string|null>=catalogue.aliases
const shape=computed(()=>catalogue.icons.find(i=>i.name===(aliases[props.name]??props.name))?.body??catalogue.icons.find(i=>i.name==='fallback')!.body)
</script>
<template><svg v-if="name==='brand'" :class="className" viewBox="0 0 128 128" aria-hidden="true"><path fill="#169F96" d="M20 29 38 32 61 46V98L38 83 20 80Z"/><path fill="#56CABC" d="M26 36 38 38 55 49V87L39 77 26 75Z"/><path fill="#CD5A89" d="M108 29 90 32 67 46V98L90 83 108 80Z"/><path fill="#F1A0BF" d="M102 36 90 38 73 49V87L89 77 102 75Z"/></svg><svg v-else :class="className" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" v-html="shape" /></template>
