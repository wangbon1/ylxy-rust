<script setup lang="ts">
import catalogue from '../design/icons.json'
import brandBook from '../assets/brand-book.png'
import { computed } from 'vue'
const props=defineProps<{name:string;className?:string}>()
const aliases:Record<string,string|null>=catalogue.aliases
const shape=computed(()=>catalogue.icons.find(i=>i.name===(aliases[props.name]??props.name))?.body??catalogue.icons.find(i=>i.name==='fallback')!.body)
</script>
<template><img v-if="name==='brand'" :class="className" :src="brandBook" alt="" aria-hidden="true"/><svg v-else :class="className" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" v-html="shape" /></template>
