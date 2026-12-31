/*
 * Copyright (c) 2026-2027. caoccao.com Sam Cao
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

package com.caoccao.swc4j.compiler.jdk17.ast.expr.callexpr;

import com.caoccao.swc4j.ast.expr.Swc4jAstExprOrSpread;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstNull;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsTypeParam;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsTypeParamDecl;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsTypeParamInstantiation;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.Argument;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.MemberResolver;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CallUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CodeGeneratorUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.HeritageUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.LineNumberUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ValueConversionUtils;
import com.caoccao.swc4j.compiler.memory.MemberAccess;
import com.caoccao.swc4j.compiler.memory.MethodInfo;
import com.caoccao.swc4j.compiler.memory.ScopedFunctionalInterfaceRegistry.SamMethodInfo;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.Set;

/**
 * Generates the calls of functions that are values, such as arrow functions in variables.
 */
public final class CallExpressionForFunctionalInterfaceProcessor {
    private final ByteCodeCompiler compiler;

    /**
     * Constructs a new CallExpressionForFunctionalInterfaceProcessor.
     *
     * @param compiler the bytecode compiler instance
     */
    public CallExpressionForFunctionalInterfaceProcessor(ByteCodeCompiler compiler) {
        this.compiler = compiler;
    }

    /**
     * Mark an argument that is omitted or evaluates to undefined.
     */
    private static void setOmitted(CodeBuilder code, ClassWriter classWriter, int slot, int index) {
        code.aload(slot);
        CodeGeneratorUtils.loadInt(code, classWriter, index);
        code.invokevirtual(classWriter.getConstantPool().addMethodRef("java/util/BitSet", "set", "(I)V"));
    }

    /**
     * Generate the arguments and the call of the single abstract method of a functional interface. The function is on the
     * stack.
     *
     * @param code         the code builder
     * @param classWriter  the class writer
     * @param ast          the call
     * @param functionType the type of the function
     * @param args         the arguments
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public void generateCall(
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAst ast,
            GenericTypeInfo.ElementType functionType,
            List<Swc4jAstExprOrSpread> args) throws Swc4jByteCodeCompilerException {
        String interfaceName = TypeConversionUtils.descriptorToInternalName(functionType.type());
        SamMethodInfo samInfo =
                compiler.getMemory().getScopedFunctionalInterfaceRegistry().getSamMethodInfo(interfaceName);
        List<Argument> arguments = new ArrayList<>(CallUtils.inferArguments(compiler, args, "function calls"));
        List<String> paramTypes = samInfo.paramTypes();
        int fixedCount = samInfo.isVarArgs() ? paramTypes.size() - 1 : paramTypes.size();
        if (!samInfo.isVarArgs() && args.size() > fixedCount) {
            throw getException(ast, "Expected " + fixedCount + " arguments but got " + args.size());
        }
        GenericTypeInfo functionTypeInfo = compiler.getFunctionTypeResolver().getFunctionTypeInfo(functionType);
        int requiredCount = functionTypeInfo == null ? 0 : functionTypeInfo.getRequiredParameterCount();
        if (args.size() < requiredCount) {
            throw getException(ast, "Expected at least " + requiredCount + " arguments but got " + args.size());
        }
        int functionSlot = -1;
        int omissionSlot = -1;
        for (int i = 0; i < fixedCount; i++) {
            boolean omitted = i >= arguments.size() || Argument.TYPE_UNDEFINED.equals(arguments.get(i).type());
            if (!TypeConversionUtils.isPrimitiveType(paramTypes.get(i)) && (omitted || arguments.get(i).undefinedOnly())) {
                if (functionSlot < 0) {
                    var locals = compiler.getMemory().getCompilationContext().getLocalVariableTable();
                    functionSlot = locals.allocateTemporary(ConstantJavaType.LJAVA_LANG_OBJECT);
                    omissionSlot = locals.allocateTemporary("Ljava/util/BitSet;");
                    code.dup();
                    code.astore(functionSlot);
                    var cp = classWriter.getConstantPool();
                    code.newInstance(cp.addClass("java/util/BitSet"));
                    code.dup();
                    code.invokespecial(cp.addMethodRef("java/util/BitSet", "<init>", "()V"));
                    code.astore(omissionSlot);
                }
                if (omitted) {
                    setOmitted(code, classWriter, omissionSlot, i);
                }
            }
        }
        for (int i = args.size(); i < fixedCount; i++) {
            if (TypeConversionUtils.isPrimitiveType(paramTypes.get(i))) {
                throw getException(ast, "Expected at least " + (i + 1) + " arguments but got " + args.size());
            }
            arguments.add(new Argument(Swc4jAstNull.create(), CodeBuilder.TYPE_NULL));
        }
        if (samInfo.isVarArgs()) {
            MethodInfo methodInfo = new MethodInfo(
                    samInfo.methodName(), samInfo.methodDescriptor(), samInfo.returnType(), false, true, false,
                    MemberAccess.PUBLIC, new MethodInfo.Signature(null, false, null,
                    functionTypeInfo == null ? List.of() : functionTypeInfo.getParameterTypes().stream()
                            .map(GenericTypeInfo.ElementType::genericTypeInfo).toList(), Set.of(), List.of(), null));
            CallUtils.generateArguments(compiler, code, classWriter, arguments,
                    new MemberResolver.ResolvedMethod(interfaceName, methodInfo, true), Map.of(), false);
        } else {
            for (int i = 0; i < fixedCount; i++) {
                GenericTypeInfo.ElementType declaredType = functionTypeInfo == null
                        ? null : functionTypeInfo.getParameterTypes().get(i);
                GenericTypeInfo.ElementType paramType = new GenericTypeInfo.ElementType(
                        paramTypes.get(i), declaredType == null ? null : declaredType.genericTypeInfo());
                // A parameter whose type is a type argument is an object in the class file
                boolean isErased = declaredType != null && !ConstantJavaType.ABBR_VOID.equals(declaredType.type())
                        && !TypeConversionUtils.isPrimitiveType(paramType.type());
                CallUtils.generateArgument(compiler, code, classWriter, arguments.get(i).expr(), paramType,
                        isErased ? declaredType : paramType);
                if (arguments.get(i).undefinedOnly() && !TypeConversionUtils.isPrimitiveType(paramType.type())) {
                    code.dup();
                    List<Integer> present = List.of(code.getCurrentOffset());
                    code.ifnonnull(0);
                    setOmitted(code, classWriter, omissionSlot, i);
                    CodeGeneratorUtils.patchBranches(code, present);
                }
            }
        }
        if (functionSlot >= 0) {
            var cp = classWriter.getConstantPool();
            code.aload(functionSlot);
            code.aload(omissionSlot);
            code.invokestatic(cp.addMethodRef("com/caoccao/swc4j/compiler/jdk17/ast/utils/FunctionApiUtils",
                    "omitArguments", "(Ljava/lang/Object;Ljava/util/BitSet;)V"));
        }
        LineNumberUtils.setLineNumber(compiler, code, ast);
        CallUtils.generateInterfaceCall(
                code, classWriter, interfaceName, samInfo.methodName(), samInfo.methodDescriptor());
        String returnType = getReturnElementType(functionType).type();
        if (!returnType.equals(samInfo.returnType())) {
            ValueConversionUtils.convertElement(
                    compiler, code, classWriter, ast, samInfo.returnType(), returnType);
        }
    }

    private Swc4jByteCodeCompilerException getException(ISwc4jAst ast, String message) {
        return new Swc4jByteCodeCompilerException(
                compiler.getMemory().getScopedSourceCode().getSourceCode(), ast, message);
    }

    /**
     * Get the type of the result of a function.
     *
     * @param functionType the type of the function
     * @return the type
     */
    public GenericTypeInfo.ElementType getReturnElementType(GenericTypeInfo.ElementType functionType) {
        String returnType = getReturnType(functionType.type());
        GenericTypeInfo functionTypeInfo = compiler.getFunctionTypeResolver().getFunctionTypeInfo(functionType);
        GenericTypeInfo.ElementType declaredType = functionTypeInfo == null ? null : functionTypeInfo.getReturnType();
        if (declaredType == null) {
            return new GenericTypeInfo.ElementType(returnType, null);
        }
        boolean isErased = !TypeConversionUtils.isPrimitiveType(returnType)
                && !ConstantJavaType.ABBR_VOID.equals(returnType)
                && !ConstantJavaType.ABBR_VOID.equals(declaredType.type());
        return new GenericTypeInfo.ElementType(
                isErased ? declaredType.getBoxedType() : returnType, declaredType.genericTypeInfo());
    }

    /**
     * Get the type of the result of a function.
     *
     * @param type the type of the function
     * @return the descriptor, or null if the type is not the one of a function
     */
    public String getReturnType(String type) {
        return compiler.getMemory().getScopedFunctionalInterfaceRegistry().getReturnType(type);
    }

    /**
     * Replace the type parameters of a generic function, such as {@code <T>(list: Array<T>) => T}, for a call.
     *
     * @param functionType the type of the function
     * @param typeArgs     the type arguments of the call
     * @param args         the arguments, whose types are used if the call has no type arguments
     * @return the type of the function in this call
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public GenericTypeInfo.ElementType resolveTypeArguments(
            GenericTypeInfo.ElementType functionType,
            Optional<Swc4jAstTsTypeParamInstantiation> typeArgs,
            List<Swc4jAstExprOrSpread> args) throws Swc4jByteCodeCompilerException {
        GenericTypeInfo functionTypeInfo =
                functionType.isKind(GenericTypeInfo.Kind.FUNCTION) ? functionType.genericTypeInfo() : null;
        List<Swc4jAstTsTypeParam> typeParams = new ArrayList<>();
        for (Object variable : functionTypeInfo == null ? Set.of() : functionTypeInfo.getVariables()) {
            // The type parameters of the functions and classes around the call keep their meaning
            if (variable instanceof Swc4jAstTsTypeParam typeParam && compiler.getMemory().getCompilationContext()
                    .getTypeParam(typeParam.getName().getSym()) != typeParam) {
                typeParams.add(typeParam);
            }
        }
        if (typeParams.isEmpty()) {
            return functionType;
        }
        Map<Object, GenericTypeInfo.ElementType> typeArguments = new HashMap<>();
        List<GenericTypeInfo.ElementType> types = compiler.getTypeResolver().toTypeArguments(typeArgs);
        if (types.isEmpty()) {
            SamMethodInfo samInfo = compiler.getMemory().getScopedFunctionalInterfaceRegistry()
                    .getSamMethodInfo(TypeConversionUtils.descriptorToInternalName(functionType.type()));
            List<GenericTypeInfo> paramTypeInfos = new ArrayList<>();
            functionTypeInfo.getParameterTypes().forEach(paramType -> paramTypeInfos.add(paramType.genericTypeInfo()));
            MethodInfo methodInfo = new MethodInfo(samInfo.methodName(), samInfo.methodDescriptor(), samInfo.returnType(),
                    false, samInfo.isVarArgs(), false, MemberAccess.PUBLIC, new MethodInfo.Signature(
                    null, false, null, paramTypeInfos, Set.of(), typeParams, null));
            typeArguments.putAll(CallUtils.inferTypeArguments(compiler, typeParams, methodInfo,
                    CallUtils.inferArguments(compiler, args, "function calls"), Map.of()));
        } else {
            if (typeParams.get(0).getParent() instanceof Swc4jAstTsTypeParamDecl declaration) {
                types = HeritageUtils.complete(compiler, typeArgs.get(), declaration.getParams(), types);
            }
            for (Swc4jAstTsTypeParam typeParam : typeParams) {
                int index = typeParam.getParent() instanceof Swc4jAstTsTypeParamDecl typeParamDecl
                        ? typeParamDecl.getParams().indexOf(typeParam) : -1;
                if (index >= 0 && index < types.size() && !ConstantJavaType.ABBR_VOID.equals(types.get(index).type())) {
                    typeArguments.put(typeParam, types.get(index));
                }
            }
        }
        return functionType.withTypeInfo(functionTypeInfo.substitute(typeArguments));
    }
}
