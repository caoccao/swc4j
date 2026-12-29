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

import com.caoccao.swc4j.ast.expr.Swc4jAstCallExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstSuperPropExpr;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.jdk17.Argument;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.MemberResolver;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CallUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ClassHierarchyUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.LineNumberUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.MemberAccessorUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ThisUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ValueConversionUtils;
import com.caoccao.swc4j.compiler.memory.CompilationContext;
import com.caoccao.swc4j.compiler.memory.MethodInfo;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.List;
import java.util.Map;

/**
 * Generates bytecode for super.method() calls.
 * Uses invokespecial to call the parent class method.
 */
public final class CallExpressionForSuperMethodProcessor extends BaseAstProcessor<Swc4jAstCallExpr> {
    /**
     * Constructs a new CallExpressionForSuperMethodProcessor.
     *
     * @param compiler the bytecode compiler instance
     */
    public CallExpressionForSuperMethodProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    private MemberResolver.ResolvedMethod findMethod(Swc4jAstCallExpr callExpr, List<Argument> args)
            throws Swc4jByteCodeCompilerException {
        String methodName = AstUtils.extractSuperPropertyName(
                getSourceCode(), (Swc4jAstSuperPropExpr) callExpr.getCallee());
        CompilationContext context = compiler.getMemory().getCompilationContext();
        String currentClass = context.getLexicalClassInternalName();
        if (currentClass == null) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), callExpr, "super.method() call outside of class context");
        }
        String superClass = ClassHierarchyUtils.getSuperClass(compiler, currentClass);
        MemberResolver.ResolvedMethod method =
                compiler.getMemberResolver().findMethod(callExpr, superClass, methodName, args, null);
        String owner = superClass;
        if (method == null || method.methodInfo().isAbstract()) {
            // An interface can have the implementation
            for (String superType : ClassHierarchyUtils.getSuperTypes(compiler, currentClass)) {
                MemberResolver.ResolvedMethod interfaceMethod = superType.equals(superClass) ? null
                        : compiler.getMemberResolver().findMethod(callExpr, superType, methodName, args, null);
                if (interfaceMethod != null && !interfaceMethod.methodInfo().isAbstract()) {
                    method = interfaceMethod;
                    owner = superType;
                    break;
                }
            }
        }
        if (method == null) {
            throw CallUtils.getNotFoundException(
                    compiler, callExpr, superClass.replace('/', '.') + "." + methodName, args);
        }
        if (method.methodInfo().isAbstract()) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), callExpr,
                    "Abstract method '" + methodName + "' of " + owner.replace('/', '.') + " cannot be called by super");
        }
        return new MemberResolver.ResolvedMethod(owner, method.methodInfo(), !owner.equals(superClass));
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstCallExpr callExpr,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        List<Argument> args = CallUtils.inferArguments(compiler, callExpr.getArgs(), "super method calls");
        MemberResolver.ResolvedMethod method = findMethod(callExpr, args);
        MethodInfo methodInfo = method.methodInfo();
        if (methodInfo.isStatic() != context.isStaticContext()) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), callExpr, "Method '" + methodInfo.methodName() + "' is "
                    + (methodInfo.isStatic() ? "static" : "not static"));
        }
        if (!methodInfo.isStatic()) {
            ThisUtils.loadThis(compiler, code, classWriter, callExpr);
        }
        Map<Object, GenericTypeInfo.ElementType> typeArguments = getTypeArguments(callExpr, method, args);
        MemberResolver.ResolvedMethod invokedMethod = CallUtils.generateArguments(
                compiler, code, classWriter, args, getFullMethod(method), typeArguments, true);
        LineNumberUtils.setLineNumber(compiler, code, callExpr);
        MemberAccessorUtils.generateSuperCall(compiler, code, classWriter, callExpr, invokedMethod);
        String declaredType = CallUtils.getReturnType(method, typeArguments).type();
        if (!declaredType.equals(methodInfo.returnType())) {
            ValueConversionUtils.convertElement(
                    compiler, code, classWriter, callExpr, methodInfo.returnType(), declaredType);
        }
        if (methodInfo.signature().isReturningThis()) {
            code.checkcast(classWriter.getConstantPool().addClass(context.getLexicalClassInternalName()));
        }
    }

    /**
     * Get the method that an overload for omitted arguments stands for. The overload would call an override instead.
     *
     * @param method the method that the arguments select
     * @return the method with all parameters
     */
    private MemberResolver.ResolvedMethod getFullMethod(MemberResolver.ResolvedMethod method) {
        MethodInfo methodInfo = method.methodInfo();
        if (!methodInfo.isDefaultOverload() || methodInfo.isStatic()) {
            return method;
        }
        for (MemberResolver.ResolvedMethod fullMethod : compiler.getMemberResolver()
                .getMethodsByJvmName(method.owner(), methodInfo.methodName())) {
            MethodInfo fullMethodInfo = fullMethod.methodInfo();
            if (fullMethodInfo.descriptor().equals(methodInfo.signature().fullDescriptor())) {
                return new MemberResolver.ResolvedMethod(method.owner(), fullMethodInfo, method.isInterface());
            }
        }
        return method;
    }

    private Map<Object, GenericTypeInfo.ElementType> getTypeArguments(
            Swc4jAstCallExpr callExpr, MemberResolver.ResolvedMethod method, List<Argument> args)
            throws Swc4jByteCodeCompilerException {
        return CallUtils.getTypeArguments(compiler, new GenericTypeInfo.ElementType("L" + compiler.getMemory()
                        .getCompilationContext().getLexicalClassInternalName() + ";", null), method,
                callExpr.getTypeArgs(), args);
    }

    /**
     * Infer the type of a call of a method of the superclass.
     *
     * @param callExpr the call
     * @return the type
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public GenericTypeInfo.ElementType inferElementType(Swc4jAstCallExpr callExpr)
            throws Swc4jByteCodeCompilerException {
        List<Argument> args = CallUtils.inferArguments(compiler, callExpr.getArgs(), "super method calls");
        MemberResolver.ResolvedMethod method = findMethod(callExpr, args);
        MethodInfo methodInfo = method.methodInfo();
        return methodInfo.signature().isReturningThis() && !methodInfo.isStatic()
                ? new GenericTypeInfo.ElementType(ThisUtils.getThisType(compiler), null)
                : CallUtils.getReturnType(method, getTypeArguments(callExpr, method, args));
    }
}
