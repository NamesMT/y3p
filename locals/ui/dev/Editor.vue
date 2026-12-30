<script setup lang="ts">
import { Ellipsis } from '@lucide/vue'
import { computed, ref, watch } from 'vue'
import { AlertAction, AlertDialog, Button, Dialog, Field, IconButton, Input, Menu, MenuItem, SecretInput, Select, Textarea, toast, Tooltip } from '../src/index'

const open = defineModel<boolean>('open', { required: true })

const name = ref('')
const password = ref('')
const notes = ref('')
const kind = ref('code')
const kinds = [
  { value: 'code', label: 'Code' },
  { value: 'password', label: 'Password' },
  { value: 'token', label: 'Token' },
]
const asks = ref(false)
const isChanged = computed(() => !!(name.value || password.value || notes.value))
watch(open, () => {
  name.value = password.value = notes.value = ''
})

function change(to: boolean) {
  if (!to && isChanged.value)
    asks.value = true
  else
    open.value = to
}
</script>

<template>
  <Dialog :open="open" title="Add an entry" description="It is saved only when you press Save." @update:open="change">
    <Field id="name" label="Name">
      <Input v-model="name" />
    </Field>
    <Field id="password" label="Password">
      <SecretInput v-model="password" />
    </Field>
    <Field id="kind" label="Kind">
      <Select v-model="kind" :options="kinds" />
    </Field>
    <div class="flex gap-2">
      <Menu>
        <template #trigger>
          <IconButton id="more" label="More">
            <Ellipsis />
          </IconButton>
        </template>
        <MenuItem>Copy</MenuItem>
        <MenuItem @select="asks = true">
          Discard
        </MenuItem>
      </Menu>
      <Tooltip text="Only an example">
        <Button id="tip" kind="quiet">
          Tip
        </Button>
      </Tooltip>
      <Button id="notify" kind="quiet" @click="toast('Saved a draft', { label: 'Undo', run: () => { name = 'undone' } })">
        Notify
      </Button>
    </div>
    <Field id="notes" label="Notes">
      <Textarea v-model="notes" />
    </Field>
    <template #actions>
      <Button id="save" @click="open = false">
        Save
      </Button>
      <Button kind="quiet" @click="change(false)">
        Cancel
      </Button>
    </template>
    <AlertDialog
      v-model:open="asks"
      title="Save your changes?"
      description="You copied a new password that isn’t saved."
      cancel="Keep editing"
    >
      <template #actions>
        <AlertAction @click="open = false">
          Save
        </AlertAction>
        <AlertAction id="discard" kind="danger" @click="open = false">
          Discard
        </AlertAction>
      </template>
    </AlertDialog>
  </Dialog>
</template>
