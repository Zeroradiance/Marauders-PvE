
void FUN_1405eb770(void)

{
  undefined8 *puVar1;
  undefined8 *puVar2;
  undefined1 local_res10 [24];
  
  puVar1 = (undefined8 *)FUN_140db38c0(0x10);
  if (puVar1 == (undefined8 *)0x0) {
    puVar1 = (undefined8 *)0x0;
  }
  else {
    *(undefined4 *)(puVar1 + 1) = 0x118;
    *(undefined4 *)((longlong)puVar1 + 0xc) = 8;
    *puVar1 = &PTR_FUN_144197640;
  }
  puVar2 = (undefined8 *)FUN_141a554d0(local_res10,L"PutItemRequest",1);
  FUN_141adfce0(*puVar2,puVar1);
  return;
}


