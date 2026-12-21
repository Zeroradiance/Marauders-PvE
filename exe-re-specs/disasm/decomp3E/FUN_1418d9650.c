
void FUN_1418d9650(longlong *param_1,longlong param_2)

{
  char cVar1;
  
  *(ulonglong *)(param_2 + 0x20) =
       (ulonglong)(*(longlong *)(param_2 + 0x20) != 0) + *(longlong *)(param_2 + 0x20);
  cVar1 = (**(code **)(*param_1 + 0xb28))();
  if (cVar1 == '\0') {
    FUN_141ae7e20(L"ServerReloadTurret_Validate");
    return;
  }
                    /* WARNING: Could not recover jumptable at 0x0001418d9697. Too many branches */
                    /* WARNING: Treating indirect jump as call */
  (**(code **)(*param_1 + 0xb30))(param_1);
  return;
}


